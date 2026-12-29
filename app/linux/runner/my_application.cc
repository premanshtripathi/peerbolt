// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#include <unordered_map>
#include <unistd.h>
#include "my_application.h"

#include <flutter_linux/flutter_linux.h>

#include "flutter/generated_plugin_registrant.h"
#include "../linux_platform_plugin.h"
#include <cctype>
#include <cerrno>
#include <csignal>
#include <cstdio>
#include <cstring>
#include <ctime>
#include <dlfcn.h>
#include <fcntl.h>
#include <string>
#include <sys/wait.h>
#include <vector>

static int g_sleep_inhibit_fd = -1;
static FlMethodChannel* g_native_channel = nullptr;
static GtkWindow* g_main_window = nullptr;
static FlView* g_fl_view = nullptr;
static int g_restore_w = 0;
static int g_restore_h = 0;
static GApplication* g_app_instance = nullptr;
static gboolean g_is_drag_hovering = FALSE;
static gboolean g_minimize_to_tray = FALSE;
static gboolean g_force_quit = FALSE;

// Dynamically loaded AppIndicator3 symbols (#35) — zero build-time -dev header dependency
namespace {
using AppIndicatorPtr = void*;
using FnAppIndicatorNew = AppIndicatorPtr (*)(const char* id,
                                              const char* icon_name,
                                              int category);
using FnAppIndicatorNewWithPath = AppIndicatorPtr (*)(
    const char* id,
    const char* icon_name,
    int category,
    const char* icon_theme_path);
using FnAppIndicatorSetIconThemePath = void (*)(AppIndicatorPtr self,
                                                const char* icon_theme_path);
using FnAppIndicatorSetIconFull = void (*)(AppIndicatorPtr self,
                                           const char* icon_name,
                                           const char* icon_desc);
using FnAppIndicatorSetStatus = void (*)(AppIndicatorPtr self, int status);
using FnAppIndicatorSetMenu = void (*)(AppIndicatorPtr self, GtkMenu* menu);
using FnAppIndicatorSetTitle = void (*)(AppIndicatorPtr self, const char* title);

constexpr int kAppIndicatorCategoryCommunications = 1;
constexpr int kAppIndicatorStatusPassive = 0;
constexpr int kAppIndicatorStatusActive = 1;

void* g_indicator_lib = nullptr;
AppIndicatorPtr g_indicator = nullptr;
FnAppIndicatorSetStatus g_fn_set_status = nullptr;
GtkMenu* g_tray_menu = nullptr;
GtkWidget* g_tray_status_item = nullptr;
bool g_tray_available = false;

constexpr size_t kMaxClipboardImageBytes = 32 * 1024 * 1024;

std::string build_clipboard_image_name(const char* ext) {
  std::time_t now = std::time(nullptr);
  std::tm tm_buf{};
  localtime_r(&now, &tm_buf);
  char stamp[32];
  std::strftime(stamp, sizeof(stamp), "%Y%m%d_%H%M%S", &tm_buf);
  return std::string("Clipboard_") + stamp + ext;
}

static bool run_wl_paste_cmd(const std::vector<const char*>& argv_vec,
                             std::vector<uint8_t>& out, size_t max_bytes) {
  out.clear();
  gint stdout_fd = -1;
  GError* err = nullptr;
  std::vector<gchar*> argv;
  for (const char* a : argv_vec) argv.push_back(const_cast<gchar*>(a));
  argv.push_back(nullptr);

  GPid pid = 0;
  if (!g_spawn_async_with_pipes(
          nullptr, argv.data(), nullptr,
          static_cast<GSpawnFlags>(G_SPAWN_DO_NOT_REAP_CHILD | G_SPAWN_STDERR_TO_DEV_NULL),
          nullptr, nullptr, &pid, nullptr, &stdout_fd, nullptr, &err)) {
    if (err != nullptr) g_error_free(err);
    return false;
  }

  uint8_t buf[8192];
  bool overflow = false;
  while (true) {
    ssize_t n = read(stdout_fd, buf, sizeof(buf));
    if (n < 0 && errno == EINTR) continue;
    if (n <= 0) break;
    if (out.size() + static_cast<size_t>(n) > max_bytes) {
      overflow = true;
      break;
    }
    out.insert(out.end(), buf, buf + n);
  }
  close(stdout_fd);
  int status = 0;
  while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
  g_spawn_close_pid(pid);
  return !overflow;
}

static FlValue* read_wayland_rich_clipboard() {
  const char* wayland = g_getenv("WAYLAND_DISPLAY");
  if (wayland == nullptr || wayland[0] == '\0') return nullptr;
  gchar* wl_paste = g_find_program_in_path("wl-paste");
  if (wl_paste == nullptr) return nullptr;

  std::vector<uint8_t> types_raw;
  bool listed = run_wl_paste_cmd({wl_paste, "--list-types"}, types_raw, 65536);
  FlValue* map = fl_value_new_map();
  if (!listed || types_raw.empty()) {
    g_free(wl_paste);
    fl_value_set_string_take(map, "kind", fl_value_new_string("empty"));
    return map;
  }

  std::string types_str(reinterpret_cast<const char*>(types_raw.data()), types_raw.size());
  auto has_type = [&](const char* mime) {
    size_t pos = 0;
    std::string target(mime);
    while (pos < types_str.size()) {
      size_t end = types_str.find('\n', pos);
      if (end == std::string::npos) end = types_str.size();
      std::string line = types_str.substr(pos, end - pos);
      while (!line.empty() && (line.back() == '\r' || line.back() == ' ')) line.pop_back();
      if (line == target) return true;
      pos = end + 1;
    }
    return false;
  };

  // 1. Copied files / folders (Nautilus / Dolphin / Thunar)
  if (has_type("text/uri-list")) {
    std::vector<uint8_t> uri_raw;
    if (run_wl_paste_cmd({wl_paste, "--no-newline", "--type", "text/uri-list"}, uri_raw, 1024 * 1024) &&
        !uri_raw.empty()) {
      std::string uri_str(reinterpret_cast<const char*>(uri_raw.data()), uri_raw.size());
      FlValue* paths = fl_value_new_list();
      size_t pos = 0;
      while (pos < uri_str.size()) {
        size_t end = uri_str.find('\n', pos);
        if (end == std::string::npos) end = uri_str.size();
        std::string line = uri_str.substr(pos, end - pos);
        while (!line.empty() && (line.back() == '\r' || line.back() == ' ')) line.pop_back();
        if (!line.empty() && line[0] != '#') {
          gchar* local_path = g_filename_from_uri(line.c_str(), nullptr, nullptr);
          if (local_path != nullptr) {
            if (g_file_test(local_path, G_FILE_TEST_EXISTS)) {
              fl_value_append_take(paths, fl_value_new_string(local_path));
            }
            g_free(local_path);
          }
        }
        pos = end + 1;
      }
      if (fl_value_get_length(paths) > 0) {
        g_free(wl_paste);
        fl_value_set_string_take(map, "kind", fl_value_new_string("files"));
        fl_value_set_string_take(map, "paths", paths);
        return map;
      }
      fl_value_unref(paths);
    }
  }

  // 2. Copied screenshot / image (prefer image/png; fall back to jpeg/webp/bmp/gif)
  const char* const img_mimes[][2] = {
      {"image/png", ".png"},
      {"image/jpeg", ".jpg"},
      {"image/webp", ".webp"},
      {"image/bmp", ".bmp"},
      {"image/gif", ".gif"},
  };
  for (const auto& entry : img_mimes) {
    if (has_type(entry[0])) {
      std::vector<uint8_t> img_raw;
      if (run_wl_paste_cmd({wl_paste, "--type", entry[0]}, img_raw, kMaxClipboardImageBytes) &&
          !img_raw.empty()) {
        g_free(wl_paste);
        std::string name = build_clipboard_image_name(entry[1]);
        fl_value_set_string_take(map, "kind", fl_value_new_string("image"));
        fl_value_set_string_take(map, "mime", fl_value_new_string(entry[0]));
        fl_value_set_string_take(map, "name", fl_value_new_string(name.c_str()));
        fl_value_set_string_take(map, "bytes", fl_value_new_uint8_list(img_raw.data(), img_raw.size()));
        return map;
      }
    }
  }

  // 3. Live UTF-8 text
  const char* text_mime = has_type("text/plain;charset=utf-8")
                              ? "text/plain;charset=utf-8"
                              : (has_type("UTF8_STRING")
                                     ? "UTF8_STRING"
                                     : (has_type("text/plain") ? "text/plain" : nullptr));
  if (text_mime != nullptr) {
    std::vector<uint8_t> txt_raw;
    if (run_wl_paste_cmd({wl_paste, "--no-newline", "--type", text_mime}, txt_raw, 1024 * 1024) &&
        !txt_raw.empty()) {
      g_free(wl_paste);
      std::string text(reinterpret_cast<const char*>(txt_raw.data()), txt_raw.size());
      fl_value_set_string_take(map, "kind", fl_value_new_string("text"));
      fl_value_set_string_take(map, "text", fl_value_new_string(text.c_str()));
      return map;
    }
  }

  g_free(wl_paste);
  fl_value_set_string_take(map, "kind", fl_value_new_string("empty"));
  return map;
}

FlValue* read_linux_rich_clipboard() {
  if (FlValue* wl = read_wayland_rich_clipboard()) return wl;
  FlValue* map = fl_value_new_map();
  GtkClipboard* cb = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
  if (cb == nullptr) {
    fl_value_set_string_take(map, "kind", fl_value_new_string("empty"));
    return map;
  }

  // 1. Check copied file/folder URI list first (Nautilus, Dolphin, Thunar, etc.)
  GdkAtom uri_atom = gdk_atom_intern("text/uri-list", FALSE);
  GtkSelectionData* uri_data = gtk_clipboard_wait_for_contents(cb, uri_atom);
  if (uri_data != nullptr) {
    gchar** uris = gtk_selection_data_get_uris(uri_data);
    gtk_selection_data_free(uri_data);
    if (uris != nullptr) {
      FlValue* paths = fl_value_new_list();
      for (int i = 0; uris[i] != nullptr; ++i) {
        gchar* local_path = g_filename_from_uri(uris[i], nullptr, nullptr);
        if (local_path != nullptr) {
          if (g_file_test(local_path, G_FILE_TEST_EXISTS)) {
            fl_value_append_take(paths, fl_value_new_string(local_path));
          }
          g_free(local_path);
        }
      }
      g_strfreev(uris);
      if (fl_value_get_length(paths) > 0) {
        fl_value_set_string_take(map, "kind", fl_value_new_string("files"));
        fl_value_set_string_take(map, "paths", paths);
        return map;
      }
      fl_value_unref(paths);
    }
  }

  // 2. Check raw PNG image bytes directly (avoids unnecessary re-encoding)
  GdkAtom png_atom = gdk_atom_intern("image/png", FALSE);
  GtkSelectionData* png_data = gtk_clipboard_wait_for_contents(cb, png_atom);
  if (png_data != nullptr) {
    gint len = 0;
    const guchar* raw = gtk_selection_data_get_data_with_length(png_data, &len);
    if (raw != nullptr && len > 0 && static_cast<size_t>(len) <= kMaxClipboardImageBytes) {
      std::string name = build_clipboard_image_name(".png");
      fl_value_set_string_take(map, "kind", fl_value_new_string("image"));
      fl_value_set_string_take(map, "mime", fl_value_new_string("image/png"));
      fl_value_set_string_take(map, "name", fl_value_new_string(name.c_str()));
      fl_value_set_string_take(
          map, "bytes", fl_value_new_uint8_list(raw, static_cast<size_t>(len)));
      gtk_selection_data_free(png_data);
      return map;
    }
    gtk_selection_data_free(png_data);
  }

  // 2b. Fallback to generic GdkPixbuf image encoded to PNG in RAM
  GdkPixbuf* pixbuf = gtk_clipboard_wait_for_image(cb);
  if (pixbuf != nullptr) {
    gchar* buf = nullptr;
    gsize buf_len = 0;
    GError* err = nullptr;
    gboolean ok = gdk_pixbuf_save_to_buffer(pixbuf, &buf, &buf_len, "png", &err, nullptr);
    g_object_unref(pixbuf);
    if (err != nullptr) g_error_free(err);
    if (ok && buf != nullptr && buf_len > 0 && buf_len <= kMaxClipboardImageBytes) {
      std::string name = build_clipboard_image_name(".png");
      fl_value_set_string_take(map, "kind", fl_value_new_string("image"));
      fl_value_set_string_take(map, "mime", fl_value_new_string("image/png"));
      fl_value_set_string_take(map, "name", fl_value_new_string(name.c_str()));
      fl_value_set_string_take(
          map, "bytes",
          fl_value_new_uint8_list(reinterpret_cast<const uint8_t*>(buf), buf_len));
      g_free(buf);
      return map;
    }
    if (buf != nullptr) g_free(buf);
  }

  // 3. Fallback to plain UTF-8 text
  gchar* text = gtk_clipboard_wait_for_text(cb);
  if (text != nullptr) {
    if (text[0] != '\0') {
      fl_value_set_string_take(map, "kind", fl_value_new_string("text"));
      fl_value_set_string_take(map, "text", fl_value_new_string(text));
      g_free(text);
      return map;
    }
    g_free(text);
  }

  fl_value_set_string_take(map, "kind", fl_value_new_string("empty"));
  return map;
}

void queue_resize_recursive(GtkWidget* widget) {
  if (widget == nullptr) return;
  if (GTK_IS_CONTAINER(widget)) {
    GList* children = gtk_container_get_children(GTK_CONTAINER(widget));
    for (GList* it = children; it != nullptr; it = it->next) {
      queue_resize_recursive(GTK_WIDGET(it->data));
    }
    g_list_free(children);
  }
  gtk_widget_queue_resize(widget);
  gtk_widget_queue_draw(widget);
}

gboolean restore_wayland_size_cb(gpointer user_data) {
  if (g_main_window != nullptr &&
      gtk_widget_get_visible(GTK_WIDGET(g_main_window)) &&
      g_restore_w > 1 && g_restore_h > 1) {
    gtk_window_resize(g_main_window, g_restore_w, g_restore_h);
    if (g_fl_view != nullptr) {
      queue_resize_recursive(GTK_WIDGET(g_fl_view));
    }
    gtk_widget_queue_draw(GTK_WIDGET(g_main_window));
  }
  return G_SOURCE_REMOVE;
}

gboolean nudge_wayland_redraw_cb(gpointer user_data) {
  if (g_main_window == nullptr ||
      !gtk_widget_get_visible(GTK_WIDGET(g_main_window))) {
    return G_SOURCE_REMOVE;
  }
  if (g_fl_view != nullptr) {
    queue_resize_recursive(GTK_WIDGET(g_fl_view));
  }
  int w = 0, h = 0;
  gtk_window_get_size(g_main_window, &w, &h);
  if (w > 1 && h > 1) {
    g_restore_w = w;
    g_restore_h = h;
    gtk_window_resize(g_main_window, w + 1, h);
    g_timeout_add(20, restore_wayland_size_cb, nullptr);
  }
  return G_SOURCE_REMOVE;
}

gboolean on_window_map_event(GtkWidget* widget, GdkEvent* event, gpointer user_data) {
  if (g_fl_view != nullptr) {
    queue_resize_recursive(GTK_WIDGET(g_fl_view));
  }
  return FALSE;
}

void show_main_window() {
  if (g_main_window == nullptr) return;
  const gboolean was_hidden = !gtk_widget_get_visible(GTK_WIDGET(g_main_window));
  gtk_widget_show(GTK_WIDGET(g_main_window));
  gtk_window_deiconify(g_main_window);
  gtk_window_present(g_main_window);
  if (was_hidden) {
    if (g_fl_view != nullptr) {
      queue_resize_recursive(GTK_WIDGET(g_fl_view));
    }
    g_timeout_add(40, nudge_wayland_redraw_cb, nullptr);
  }
}

GtkWidget* g_tray_clipboard_item = nullptr;
GtkMenu* g_tray_clipboard_submenu = nullptr;

char* g_last_tray_clipboard_code = nullptr;

void on_tray_send_clipboard_clicked(GtkMenuItem* item, gpointer user_data) {
  const char* peer_id =
      static_cast<const char*>(g_object_get_data(G_OBJECT(item), "peer_id"));
  if (peer_id == nullptr || g_native_channel == nullptr) return;
  g_autoptr(FlValue) args = fl_value_new_map();
  fl_value_set_string_take(args, "peerId", fl_value_new_string(peer_id));
  fl_method_channel_invoke_method(g_native_channel, "onTraySendClipboard", args,
                                  nullptr, nullptr, nullptr);
}

void on_tray_send_clipboard_code_clicked(GtkMenuItem* item, gpointer user_data) {
  if (g_native_channel == nullptr) return;
  GtkWidget* dialog = gtk_dialog_new_with_buttons(
      "Send Clipboard by Code or IP",
      nullptr,
      GTK_DIALOG_DESTROY_WITH_PARENT,
      "_Cancel", GTK_RESPONSE_CANCEL,
      "_Send", GTK_RESPONSE_ACCEPT,
      nullptr);
  gtk_dialog_set_default_response(GTK_DIALOG(dialog), GTK_RESPONSE_ACCEPT);
  gtk_window_set_position(GTK_WINDOW(dialog), GTK_WIN_POS_CENTER);
  gtk_window_set_keep_above(GTK_WINDOW(dialog), TRUE);
  gtk_window_set_default_size(GTK_WINDOW(dialog), 360, -1);

  GtkWidget* content = gtk_dialog_get_content_area(GTK_DIALOG(dialog));
  gtk_container_set_border_width(GTK_CONTAINER(content), 12);
  gtk_box_set_spacing(GTK_BOX(content), 8);

  GtkWidget* label = gtk_label_new(
      "Enter a 6-digit PIN, PB- code, peerbolt:// URI, or IP:port:");
  gtk_widget_set_halign(label, GTK_ALIGN_START);
  gtk_box_pack_start(GTK_BOX(content), label, FALSE, FALSE, 0);

  GtkWidget* entry = gtk_entry_new();
  gtk_entry_set_placeholder_text(GTK_ENTRY(entry), "084-073, PB-..., or 192.168.x.x");
  gtk_entry_set_activates_default(GTK_ENTRY(entry), TRUE);
  if (g_last_tray_clipboard_code != nullptr && g_last_tray_clipboard_code[0] != '\0') {
    gtk_entry_set_text(GTK_ENTRY(entry), g_last_tray_clipboard_code);
    gtk_editable_select_region(GTK_EDITABLE(entry), 0, -1);
  }
  gtk_box_pack_start(GTK_BOX(content), entry, FALSE, FALSE, 0);
  gtk_widget_show_all(dialog);
  gtk_window_present(GTK_WINDOW(dialog));

  const gint resp = gtk_dialog_run(GTK_DIALOG(dialog));
  if (resp == GTK_RESPONSE_ACCEPT) {
    const char* raw = gtk_entry_get_text(GTK_ENTRY(entry));
    if (raw != nullptr) {
      g_autofree gchar* trimmed = g_strstrip(g_strdup(raw));
      if (trimmed[0] != '\0') {
        g_free(g_last_tray_clipboard_code);
        g_last_tray_clipboard_code = g_strdup(trimmed);
        g_autofree gchar* payload_id = g_strconcat("code:", trimmed, nullptr);
        g_autoptr(FlValue) args = fl_value_new_map();
        fl_value_set_string_take(args, "peerId", fl_value_new_string(payload_id));
        fl_method_channel_invoke_method(g_native_channel, "onTraySendClipboard", args,
                                        nullptr, nullptr, nullptr);
      }
    }
  }
  gtk_widget_destroy(dialog);
}

void rebuild_tray_clipboard_submenu(FlValue* peers_list) {
  if (g_tray_clipboard_item == nullptr) return;
  if (g_tray_clipboard_submenu != nullptr) {
    GList* children =
        gtk_container_get_children(GTK_CONTAINER(g_tray_clipboard_submenu));
    for (GList* it = children; it != nullptr; it = it->next) {
      gtk_widget_destroy(GTK_WIDGET(it->data));
    }
    g_list_free(children);
  } else {
    g_tray_clipboard_submenu = GTK_MENU(gtk_menu_new());
    gtk_menu_item_set_submenu(GTK_MENU_ITEM(g_tray_clipboard_item),
                              GTK_WIDGET(g_tray_clipboard_submenu));
  }

  size_t added = 0;
  if (peers_list != nullptr && fl_value_get_type(peers_list) == FL_VALUE_TYPE_LIST) {
    const size_t n = fl_value_get_length(peers_list);
    for (size_t i = 0; i < n; ++i) {
      FlValue* item_val = fl_value_get_list_value(peers_list, i);
      if (item_val == nullptr || fl_value_get_type(item_val) != FL_VALUE_TYPE_MAP) {
        continue;
      }
      FlValue* id_val = fl_value_lookup_string(item_val, "peerId");
      FlValue* name_val = fl_value_lookup_string(item_val, "displayName");
      if (id_val == nullptr || fl_value_get_type(id_val) != FL_VALUE_TYPE_STRING ||
          name_val == nullptr || fl_value_get_type(name_val) != FL_VALUE_TYPE_STRING) {
        continue;
      }
      const char* pid = fl_value_get_string(id_val);
      const char* name = fl_value_get_string(name_val);
      GtkWidget* mi = gtk_menu_item_new_with_label(name);
      g_object_set_data_full(G_OBJECT(mi), "peer_id", g_strdup(pid), g_free);
      g_signal_connect(mi, "activate",
                       G_CALLBACK(on_tray_send_clipboard_clicked), nullptr);
      gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_clipboard_submenu), mi);
      ++added;
    }
  }
  if (added == 0) {
    GtkWidget* empty_mi = gtk_menu_item_new_with_label("No online trusted peers");
    gtk_widget_set_sensitive(empty_mi, FALSE);
    gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_clipboard_submenu), empty_mi);
  }
  gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_clipboard_submenu),
                        gtk_separator_menu_item_new());
  GtkWidget* code_mi = gtk_menu_item_new_with_label("Enter Code / IP…");
  g_signal_connect(code_mi, "activate",
                   G_CALLBACK(on_tray_send_clipboard_code_clicked), nullptr);
  gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_clipboard_submenu), code_mi);
  gtk_widget_show_all(GTK_WIDGET(g_tray_clipboard_submenu));
}

static bool has_png_magic(const uint8_t* data, size_t len) {
  static constexpr uint8_t kPngSig[8] = {0x89, 'P', 'N', 'G', '\r', '\n', 0x1A, '\n'};
  return data != nullptr && len >= sizeof(kPngSig) &&
         memcmp(data, kPngSig, sizeof(kPngSig)) == 0;
}

static bool write_all_fd(int fd, const uint8_t* data, size_t len) {
  static bool sigpipe_ignored = false;
  if (!sigpipe_ignored) {
    std::signal(SIGPIPE, SIG_IGN);
    sigpipe_ignored = true;
  }
  size_t written = 0;
  while (written < len) {
    ssize_t n = write(fd, data + written, len - written);
    if (n > 0) {
      written += static_cast<size_t>(n);
    } else if (n < 0 && errno == EINTR) {
      continue;
    } else {
      return false;
    }
  }
  return true;
}

static bool spawn_wl_copy_payload(const char* mime, const uint8_t* data, size_t len) {
  if (mime == nullptr || data == nullptr || len == 0) return false;
  gchar* wl_copy = g_find_program_in_path("wl-copy");
  if (wl_copy == nullptr) return false;
  const gchar* argv[] = {wl_copy, "--type", mime, nullptr};
  gint stdin_fd = -1;
  GError* err = nullptr;
  bool ok = false;
  if (g_spawn_async_with_pipes(
          nullptr, const_cast<gchar**>(argv), nullptr,
          static_cast<GSpawnFlags>(G_SPAWN_STDOUT_TO_DEV_NULL | G_SPAWN_STDERR_TO_DEV_NULL),
          nullptr, nullptr, nullptr, &stdin_fd, nullptr, nullptr, &err)) {
    ok = write_all_fd(stdin_fd, data, len);
    close(stdin_fd);
  }
  if (err != nullptr) g_error_free(err);
  g_free(wl_copy);
  return ok;
}

static bool is_linux_window_active() {
  return g_main_window != nullptr &&
         gtk_widget_get_visible(GTK_WIDGET(g_main_window)) &&
         gtk_window_is_active(g_main_window);
}

static bool write_linux_clipboard_image(const char* path) {
  if (path == nullptr || path[0] == '\0') return false;
  if (!g_file_test(path, G_FILE_TEST_IS_REGULAR)) return false;

  constexpr size_t kMaxCopyImageBytes = 64 * 1024 * 1024;
  GError* pb_err = nullptr;
  GdkPixbuf* pixbuf = gdk_pixbuf_new_from_file(path, &pb_err);
  if (pb_err != nullptr) g_error_free(pb_err);

  const char* wayland = g_getenv("WAYLAND_DISPLAY");
  const bool is_wayland = (wayland != nullptr && wayland[0] != '\0');
  const bool window_active = is_linux_window_active();

  // Single-writer policy to avoid duplicate clipboard history entries:
  // - On X11 or when our GTK window is focused on Wayland, use GTK3 exclusively
  //   (properly rejects text/plain probes so clipboard managers store a clean thumbnail).
  // - When unfocused on Wayland (background auto-copy), use wl-copy exclusively
  //   with PNG bytes (falling back to GTK3 only if wl-copy is unavailable).
  if (!is_wayland || window_active) {
    bool ok = false;
    if (pixbuf != nullptr) {
      GtkClipboard* cb = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
      if (cb != nullptr) {
        gtk_clipboard_set_image(cb, pixbuf);
        gtk_clipboard_store(cb);
        ok = true;
      }
      g_object_unref(pixbuf);
    }
    return ok;
  }

  std::vector<uint8_t> png_bytes;
  gchar* raw_file = nullptr;
  gsize raw_len = 0;
  if (g_file_get_contents(path, &raw_file, &raw_len, nullptr) &&
      raw_file != nullptr && raw_len > 0 && raw_len <= kMaxCopyImageBytes &&
      has_png_magic(reinterpret_cast<const uint8_t*>(raw_file), raw_len)) {
    png_bytes.assign(
        reinterpret_cast<const uint8_t*>(raw_file),
        reinterpret_cast<const uint8_t*>(raw_file) + raw_len);
  }
  if (raw_file != nullptr) g_free(raw_file);

  if (png_bytes.empty() && pixbuf != nullptr) {
    gchar* enc_buf = nullptr;
    gsize enc_len = 0;
    GError* enc_err = nullptr;
    if (gdk_pixbuf_save_to_buffer(pixbuf, &enc_buf, &enc_len, "png", &enc_err, nullptr) &&
        enc_buf != nullptr && enc_len > 0 && enc_len <= kMaxCopyImageBytes) {
      png_bytes.assign(
          reinterpret_cast<const uint8_t*>(enc_buf),
          reinterpret_cast<const uint8_t*>(enc_buf) + enc_len);
    }
    if (enc_err != nullptr) g_error_free(enc_err);
    if (enc_buf != nullptr) g_free(enc_buf);
  }

  bool ok = false;
  if (!png_bytes.empty()) {
    ok = spawn_wl_copy_payload("image/png", png_bytes.data(), png_bytes.size());
  }
  if (!ok && pixbuf != nullptr) {
    GtkClipboard* cb = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
    if (cb != nullptr) {
      gtk_clipboard_set_image(cb, pixbuf);
      gtk_clipboard_store(cb);
    }
  }
  if (pixbuf != nullptr) g_object_unref(pixbuf);
  return ok;
}

static bool write_linux_clipboard_text(const char* text) {
  if (text == nullptr || text[0] == '\0') return false;
  const char* wayland = g_getenv("WAYLAND_DISPLAY");
  const bool is_wayland = (wayland != nullptr && wayland[0] != '\0');
  const bool window_active = is_linux_window_active();

  if (!is_wayland || window_active) {
    GtkClipboard* cb = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
    if (cb != nullptr) {
      gtk_clipboard_set_text(cb, text, -1);
      gtk_clipboard_store(cb);
      return true;
    }
    return false;
  }

  if (spawn_wl_copy_payload(
          "text/plain;charset=utf-8",
          reinterpret_cast<const uint8_t*>(text),
          strlen(text))) {
    return true;
  }

  GtkClipboard* cb = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
  if (cb != nullptr) {
    gtk_clipboard_set_text(cb, text, -1);
    gtk_clipboard_store(cb);
  }
  return false;
}

struct LinuxNotifAction {
  std::string id;
  std::string label;
};

struct LinuxNotifMeta {
  int dart_id;
  int session_id;
  std::string copy_text;
};

static GDBusConnection* g_notif_bus = nullptr;
static guint g_notif_signal_sub = 0;
static guint g_notif_closed_sub = 0;
static std::unordered_map<guint32, LinuxNotifMeta> g_dbus_notif_meta;
static std::unordered_map<int, guint32> g_dart_to_dbus_notif;
static std::unordered_map<int, bool> g_pending_dismiss_dart_ids;

static void on_linux_notification_closed(GDBusConnection*, const gchar*,
                                         const gchar*, const gchar*,
                                         const gchar*, GVariant* params,
                                         gpointer) {
  guint32 dbus_id = 0;
  guint32 reason = 0;
  g_variant_get(params, "(uu)", &dbus_id, &reason);
  (void)reason;
  auto it = g_dbus_notif_meta.find(dbus_id);
  if (it != g_dbus_notif_meta.end()) {
    int dart_id = it->second.dart_id;
    auto dit = g_dart_to_dbus_notif.find(dart_id);
    if (dit != g_dart_to_dbus_notif.end() && dit->second == dbus_id) {
      g_dart_to_dbus_notif.erase(dit);
    }
    g_dbus_notif_meta.erase(it);
  }
}

static void on_linux_notification_action_invoked(GDBusConnection*, const gchar*,
                                                 const gchar*, const gchar*,
                                                 const gchar*, GVariant* params,
                                                 gpointer) {
  guint32 dbus_id = 0;
  const gchar* action_key = nullptr;
  g_variant_get(params, "(u&s)", &dbus_id, &action_key);
  if (action_key == nullptr) return;
  auto it = g_dbus_notif_meta.find(dbus_id);
  LinuxNotifMeta meta{0, 0, ""};
  if (it != g_dbus_notif_meta.end()) {
    meta = it->second;
    g_dart_to_dbus_notif.erase(meta.dart_id);
    g_dbus_notif_meta.erase(it);
  }
  if (strcmp(action_key, "default") == 0) {
    show_main_window();
    return;
  }
  if (strcmp(action_key, "review") == 0 ||
      strcmp(action_key, "open_trusted") == 0 ||
      strcmp(action_key, "open_partials") == 0 ||
      strcmp(action_key, "open_history") == 0) {
    show_main_window();
  }
  if (strcmp(action_key, "copy") == 0 && !meta.copy_text.empty()) {
    write_linux_clipboard_text(meta.copy_text.c_str());
  }
  if (g_native_channel != nullptr) {
    g_autoptr(FlValue) args = fl_value_new_map();
    fl_value_set_string_take(args, "actionId", fl_value_new_string(action_key));
    fl_value_set_string_take(args, "session", fl_value_new_int(meta.session_id));
    fl_value_set_string_take(args, "id", fl_value_new_int(meta.dart_id));
    if (!meta.copy_text.empty()) {
      fl_value_set_string_take(args, "copyText", fl_value_new_string(meta.copy_text.c_str()));
    }
    fl_method_channel_invoke_method(g_native_channel, "onNotificationAction", args, nullptr, nullptr, nullptr);
  }
}

static bool ensure_notif_bus() {
  if (g_notif_bus != nullptr) return true;
  GError* err = nullptr;
  g_notif_bus = g_bus_get_sync(G_BUS_TYPE_SESSION, nullptr, &err);
  if (err != nullptr) g_error_free(err);
  if (g_notif_bus == nullptr) return false;
  g_notif_signal_sub = g_dbus_connection_signal_subscribe(
      g_notif_bus, "org.freedesktop.Notifications", "org.freedesktop.Notifications",
      "ActionInvoked", "/org/freedesktop/Notifications", nullptr,
      G_DBUS_SIGNAL_FLAGS_NONE, on_linux_notification_action_invoked, nullptr, nullptr);
  g_notif_closed_sub = g_dbus_connection_signal_subscribe(
      g_notif_bus, "org.freedesktop.Notifications", "org.freedesktop.Notifications",
      "NotificationClosed", "/org/freedesktop/Notifications", nullptr,
      G_DBUS_SIGNAL_FLAGS_NONE, on_linux_notification_closed, nullptr, nullptr);
  return true;
}

static void on_linux_notify_reply(GObject* src, GAsyncResult* res, gpointer user_data) {
  LinuxNotifMeta* meta = static_cast<LinuxNotifMeta*>(user_data);
  GError* err = nullptr;
  GVariant* ret = g_dbus_connection_call_finish(G_DBUS_CONNECTION(src), res, &err);
  if (ret != nullptr) {
    guint32 dbus_id = 0;
    g_variant_get(ret, "(u)", &dbus_id);
    if (dbus_id > 0) {
      if (meta->dart_id != 0 &&
          g_pending_dismiss_dart_ids.erase(meta->dart_id) > 0) {
        if (g_notif_bus != nullptr) {
          g_dbus_connection_call(
              g_notif_bus, "org.freedesktop.Notifications",
              "/org/freedesktop/Notifications", "org.freedesktop.Notifications",
              "CloseNotification", g_variant_new("(u)", dbus_id), nullptr,
              G_DBUS_CALL_FLAGS_NONE, 2000, nullptr, nullptr, nullptr);
        }
      } else {
        g_dbus_notif_meta[dbus_id] = *meta;
        if (meta->dart_id != 0) g_dart_to_dbus_notif[meta->dart_id] = dbus_id;
      }
    }
    g_variant_unref(ret);
  }
  if (err != nullptr) g_error_free(err);
  delete meta;
}

static bool show_linux_notification_ex(
    const char* title, const char* body, bool urgent, int dart_id, int session_id,
    const std::vector<LinuxNotifAction>& actions,
    const std::string& copy_text) {
  if (!ensure_notif_bus()) return false;

  guint32 replaces_id = 0;
  if (dart_id != 0) {
    g_pending_dismiss_dart_ids.erase(dart_id);
    auto it = g_dart_to_dbus_notif.find(dart_id);
    if (it != g_dart_to_dbus_notif.end()) replaces_id = it->second;
  }

  GVariantBuilder actions_builder;
  g_variant_builder_init(&actions_builder, G_VARIANT_TYPE("as"));
  g_variant_builder_add(&actions_builder, "s", "default");
  g_variant_builder_add(&actions_builder, "s", "Open");
  for (const auto& act : actions) {
    g_variant_builder_add(&actions_builder, "s", act.id.c_str());
    g_variant_builder_add(&actions_builder, "s", act.label.c_str());
  }

  GVariantBuilder hints_builder;
  g_variant_builder_init(&hints_builder, G_VARIANT_TYPE("a{sv}"));
  const guchar urgency_level = (urgent && !actions.empty()) ? 2 : 1;
  g_variant_builder_add(&hints_builder, "{sv}", "urgency",
                        g_variant_new_byte(urgency_level));
  g_variant_builder_add(&hints_builder, "{sv}", "desktop-entry",
                        g_variant_new_string("in.premansh.peerbolt"));
  g_variant_builder_add(&hints_builder, "{sv}", "category",
                        g_variant_new_string(urgent ? "transfer.arrive" : "transfer.complete"));

  GVariant* params = g_variant_new(
      "(susssasa{sv}i)", "PeerBolt", replaces_id,
      "network-transmit-receive", title != nullptr ? title : "PeerBolt",
      body != nullptr ? body : "", &actions_builder, &hints_builder,
      urgent ? 12000 : 6000);

  auto* meta = new LinuxNotifMeta{dart_id, session_id, copy_text};
  g_dbus_connection_call(g_notif_bus, "org.freedesktop.Notifications",
                         "/org/freedesktop/Notifications",
                         "org.freedesktop.Notifications", "Notify", params,
                         G_VARIANT_TYPE("(u)"), G_DBUS_CALL_FLAGS_NONE, 3000,
                         nullptr, on_linux_notify_reply, meta);
  return true;
}

static void dismiss_linux_notification(int dart_id) {
  if (!ensure_notif_bus() || dart_id == 0) return;
  auto it = g_dart_to_dbus_notif.find(dart_id);
  if (it == g_dart_to_dbus_notif.end()) {
    g_pending_dismiss_dart_ids[dart_id] = true;
    return;
  }
  guint32 dbus_id = it->second;
  g_dart_to_dbus_notif.erase(it);
  g_dbus_notif_meta.erase(dbus_id);
  g_dbus_connection_call(g_notif_bus, "org.freedesktop.Notifications",
                         "/org/freedesktop/Notifications",
                         "org.freedesktop.Notifications", "CloseNotification",
                         g_variant_new("(u)", dbus_id), nullptr,
                         G_DBUS_CALL_FLAGS_NONE, 2000, nullptr, nullptr, nullptr);
}

void on_tray_open_clicked(GtkMenuItem* item, gpointer user_data) {
  show_main_window();
}

void on_tray_quit_clicked(GtkMenuItem* item, gpointer user_data) {
  g_force_quit = TRUE;
  if (g_app_instance != nullptr) {
    g_application_quit(g_app_instance);
  } else if (g_main_window != nullptr) {
    gtk_widget_destroy(GTK_WIDGET(g_main_window));
  }
}

std::string resolve_linux_tray_icon_dir() {
  g_autofree gchar* exe_path = g_file_read_link("/proc/self/exe", nullptr);
  if (exe_path != nullptr) {
    g_autofree gchar* exe_dir = g_path_get_dirname(exe_path);
    if (exe_dir != nullptr) {
      g_autofree gchar* bundled_icons =
          g_build_filename(exe_dir, "data", "icons", nullptr);
      g_autofree gchar* probe_png =
          g_build_filename(bundled_icons, "in.premansh.peerbolt.png", nullptr);
      g_autofree gchar* probe_svg =
          g_build_filename(bundled_icons, "in.premansh.peerbolt.svg", nullptr);
      if (g_file_test(probe_png, G_FILE_TEST_IS_REGULAR) ||
          g_file_test(probe_svg, G_FILE_TEST_IS_REGULAR)) {
        return std::string(bundled_icons);
      }
      g_autofree gchar* share_icons = g_build_filename(
          exe_dir, "..", "share", "icons", "hicolor", "256x256", "apps",
          nullptr);
      g_autofree gchar* share_png =
          g_build_filename(share_icons, "in.premansh.peerbolt.png", nullptr);
      if (g_file_test(share_png, G_FILE_TEST_IS_REGULAR)) {
        return std::string(share_icons);
      }
    }
  }
  const char* system_dirs[] = {
      "/usr/share/icons/hicolor/256x256/apps",
      "/usr/share/icons/hicolor/scalable/apps",
      "/usr/local/share/icons/hicolor/256x256/apps",
  };
  for (const char* dir : system_dirs) {
    g_autofree gchar* probe_png =
        g_build_filename(dir, "in.premansh.peerbolt.png", nullptr);
    g_autofree gchar* probe_svg =
        g_build_filename(dir, "in.premansh.peerbolt.svg", nullptr);
    if (g_file_test(probe_png, G_FILE_TEST_IS_REGULAR) ||
        g_file_test(probe_svg, G_FILE_TEST_IS_REGULAR)) {
      return std::string(dir);
    }
  }
  return std::string();
}

bool ensure_linux_tray_initialized() {
  if (g_indicator != nullptr) {
    return g_tray_available;
  }
  const char* candidates[] = {
      "libayatana-appindicator3.so.1",
      "libappindicator3.so.1",
  };
  for (const char* lib_name : candidates) {
    g_indicator_lib = dlopen(lib_name, RTLD_LAZY | RTLD_LOCAL);
    if (g_indicator_lib != nullptr) break;
  }
  if (g_indicator_lib == nullptr) {
    g_tray_available = false;
    return false;
  }

  auto fn_new = reinterpret_cast<FnAppIndicatorNew>(
      dlsym(g_indicator_lib, "app_indicator_new"));
  auto fn_new_with_path = reinterpret_cast<FnAppIndicatorNewWithPath>(
      dlsym(g_indicator_lib, "app_indicator_new_with_path"));
  auto fn_set_icon_theme_path = reinterpret_cast<FnAppIndicatorSetIconThemePath>(
      dlsym(g_indicator_lib, "app_indicator_set_icon_theme_path"));
  auto fn_set_icon_full = reinterpret_cast<FnAppIndicatorSetIconFull>(
      dlsym(g_indicator_lib, "app_indicator_set_icon_full"));
  auto fn_set_status = reinterpret_cast<FnAppIndicatorSetStatus>(
      dlsym(g_indicator_lib, "app_indicator_set_status"));
  auto fn_set_menu = reinterpret_cast<FnAppIndicatorSetMenu>(
      dlsym(g_indicator_lib, "app_indicator_set_menu"));
  auto fn_set_title = reinterpret_cast<FnAppIndicatorSetTitle>(
      dlsym(g_indicator_lib, "app_indicator_set_title"));

  if (!fn_new || !fn_set_status || !fn_set_menu) {
    dlclose(g_indicator_lib);
    g_indicator_lib = nullptr;
    g_tray_available = false;
    return false;
  }

  g_fn_set_status = fn_set_status;
  const std::string icon_dir = resolve_linux_tray_icon_dir();
  if (!icon_dir.empty()) {
    if (fn_new_with_path != nullptr) {
      g_indicator = fn_new_with_path("in.premansh.peerbolt.tray",
                                     "in.premansh.peerbolt",
                                     kAppIndicatorCategoryCommunications,
                                     icon_dir.c_str());
    } else {
      g_indicator = fn_new("in.premansh.peerbolt.tray", "in.premansh.peerbolt",
                           kAppIndicatorCategoryCommunications);
      if (g_indicator != nullptr && fn_set_icon_theme_path != nullptr) {
        fn_set_icon_theme_path(g_indicator, icon_dir.c_str());
      }
    }
    if (g_indicator != nullptr && fn_set_icon_full != nullptr) {
      fn_set_icon_full(g_indicator, "in.premansh.peerbolt", "PeerBolt");
    }
  } else {
    g_indicator = fn_new("in.premansh.peerbolt.tray", "network-transmit-receive",
                         kAppIndicatorCategoryCommunications);
  }
  if (g_indicator == nullptr) {
    g_tray_available = false;
    return false;
  }
  if (fn_set_title) {
    fn_set_title(g_indicator, "PeerBolt");
  }

  g_tray_menu = GTK_MENU(gtk_menu_new());
  g_tray_status_item = gtk_menu_item_new_with_label("PeerBolt — Ready");
  gtk_widget_set_sensitive(g_tray_status_item, FALSE);
  gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_menu), g_tray_status_item);

  gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_menu),
                        gtk_separator_menu_item_new());

  g_tray_clipboard_item = gtk_menu_item_new_with_label("Send Clipboard");
  rebuild_tray_clipboard_submenu(nullptr);
  gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_menu), g_tray_clipboard_item);

  gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_menu),
                        gtk_separator_menu_item_new());

  GtkWidget* open_item = gtk_menu_item_new_with_label("Open PeerBolt");
  g_signal_connect(open_item, "activate", G_CALLBACK(on_tray_open_clicked),
                   nullptr);
  gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_menu), open_item);

  GtkWidget* quit_item = gtk_menu_item_new_with_label("Quit PeerBolt");
  g_signal_connect(quit_item, "activate", G_CALLBACK(on_tray_quit_clicked),
                   nullptr);
  gtk_menu_shell_append(GTK_MENU_SHELL(g_tray_menu), quit_item);

  gtk_widget_show_all(GTK_WIDGET(g_tray_menu));
  fn_set_menu(g_indicator, g_tray_menu);
  g_tray_available = true;
  return true;
}

void update_linux_tray(bool enabled, const char* status_label) {
  g_minimize_to_tray = enabled ? TRUE : FALSE;
  if (enabled) {
    if (ensure_linux_tray_initialized()) {
      if (g_tray_status_item != nullptr && status_label != nullptr &&
          status_label[0] != '\0') {
        gtk_menu_item_set_label(GTK_MENU_ITEM(g_tray_status_item),
                                status_label);
      }
      if (g_fn_set_status != nullptr && g_indicator != nullptr) {
        g_fn_set_status(g_indicator, kAppIndicatorStatusActive);
      }
    }
  } else if (g_fn_set_status != nullptr && g_indicator != nullptr) {
    g_fn_set_status(g_indicator, kAppIndicatorStatusPassive);
  }
}

gboolean on_window_delete_event(GtkWidget* widget,
                                GdkEvent* event,
                                gpointer user_data) {
  if (!g_force_quit && g_minimize_to_tray && g_tray_available) {
    gtk_widget_hide(widget);
    return TRUE;
  }
  return FALSE;
}
}  // namespace

static void emit_drag_state(gboolean dragging) {
  if (g_is_drag_hovering == dragging || g_native_channel == nullptr) {
    return;
  }
  g_is_drag_hovering = dragging;
  g_autoptr(FlValue) args = fl_value_new_map();
  fl_value_set_string_take(args, "dragging", fl_value_new_bool(dragging));
  fl_method_channel_invoke_method(g_native_channel, "onDragStateChanged", args,
                                  nullptr, nullptr, nullptr);
}

static gboolean on_drag_motion(GtkWidget* widget,
                               GdkDragContext* context,
                               gint x,
                               gint y,
                               guint time,
                               gpointer user_data) {
  emit_drag_state(TRUE);
  gdk_drag_status(context, GDK_ACTION_COPY, time);
  return TRUE;
}

static void on_drag_leave(GtkWidget* widget,
                          GdkDragContext* context,
                          guint time,
                          gpointer user_data) {
  emit_drag_state(FALSE);
}

static void on_drag_data_received(GtkWidget* widget,
                                  GdkDragContext* context,
                                  gint x,
                                  gint y,
                                  GtkSelectionData* selection_data,
                                  guint info,
                                  guint time,
                                  gpointer user_data) {
  emit_drag_state(FALSE);
  gboolean success = FALSE;
  gchar** uris = gtk_selection_data_get_uris(selection_data);
  if (uris != nullptr && g_native_channel != nullptr) {
    g_autoptr(FlValue) paths = fl_value_new_list();
    for (gint i = 0; uris[i] != nullptr; ++i) {
      gchar* filename = g_filename_from_uri(uris[i], nullptr, nullptr);
      if (filename != nullptr) {
        if (g_file_test(filename, G_FILE_TEST_EXISTS)) {
          fl_value_append_take(paths, fl_value_new_string(filename));
        }
        g_free(filename);
      }
    }
    if (fl_value_get_length(paths) > 0) {
      g_autoptr(FlValue) payload = fl_value_new_map();
      fl_value_set_string_take(payload, "paths", fl_value_ref(paths));
      fl_method_channel_invoke_method(g_native_channel, "onSharedContent",
                                      payload, nullptr, nullptr, nullptr);
      success = TRUE;
    }
    g_strfreev(uris);
  }
  gtk_drag_finish(context, success, FALSE, time);
}


// Dynamically loaded libsecret-1 (org.freedesktop.secrets / GNOME Keyring / KDE KWallet)
// Zero build-time -dev header dependency; stores the 32-byte identity key inside the
// OS-encrypted login keyring and writes only an opaque `libsecret:v1:<slot_id>` reference on disk.
namespace {
constexpr const char* kLibsecretPrefix = "libsecret:v1:";
constexpr const char* kLibsecretSchemaName = "in.premansh.peerbolt.identity";
constexpr const char* kLibsecretAppAttr = "in.premansh.peerbolt";
constexpr const char* kLibsecretDefaultCollection = "default";

using SecretSchemaPtr = void*;
using FnSecretSchemaNew = SecretSchemaPtr (*)(const char* name, int flags, ...);
using FnSecretSchemaUnref = void (*)(SecretSchemaPtr schema);
using FnSecretPasswordStoreSync = gboolean (*)(const void* schema,
                                               const char* collection,
                                               const char* label,
                                               const char* password,
                                               GCancellable* cancellable,
                                               GError** error,
                                               ...);
using FnSecretPasswordLookupSync = gchar* (*)(const void* schema,
                                              GCancellable* cancellable,
                                              GError** error,
                                              ...);
using FnSecretPasswordFree = void (*)(gchar* password);

struct LibsecretApi {
  void* handle = nullptr;
  FnSecretSchemaNew schema_new = nullptr;
  FnSecretSchemaUnref schema_unref = nullptr;
  FnSecretPasswordStoreSync password_store_sync = nullptr;
  FnSecretPasswordLookupSync password_lookup_sync = nullptr;
  FnSecretPasswordFree password_free = nullptr;
  bool attempted = false;
  bool loaded = false;
};

static LibsecretApi g_libsecret;

static bool ensure_libsecret_loaded() {
  if (g_libsecret.attempted) return g_libsecret.loaded;
  g_libsecret.attempted = true;
  g_libsecret.handle = dlopen("libsecret-1.so.0", RTLD_LAZY | RTLD_LOCAL);
  if (g_libsecret.handle == nullptr) {
    return false;
  }
  g_libsecret.schema_new = reinterpret_cast<FnSecretSchemaNew>(
      dlsym(g_libsecret.handle, "secret_schema_new"));
  g_libsecret.schema_unref = reinterpret_cast<FnSecretSchemaUnref>(
      dlsym(g_libsecret.handle, "secret_schema_unref"));
  g_libsecret.password_store_sync = reinterpret_cast<FnSecretPasswordStoreSync>(
      dlsym(g_libsecret.handle, "secret_password_store_sync"));
  g_libsecret.password_lookup_sync = reinterpret_cast<FnSecretPasswordLookupSync>(
      dlsym(g_libsecret.handle, "secret_password_lookup_sync"));
  g_libsecret.password_free = reinterpret_cast<FnSecretPasswordFree>(
      dlsym(g_libsecret.handle, "secret_password_free"));
  g_libsecret.loaded = (g_libsecret.schema_new != nullptr &&
                        g_libsecret.schema_unref != nullptr &&
                        g_libsecret.password_store_sync != nullptr &&
                        g_libsecret.password_lookup_sync != nullptr &&
                        g_libsecret.password_free != nullptr);
  return g_libsecret.loaded;
}

static bool is_valid_hex_of_len(const std::string& s, size_t expected_len) {
  if (s.size() != expected_len) return false;
  for (unsigned char c : s) {
    if (!std::isxdigit(c)) return false;
  }
  return true;
}

static bool generate_random_slot_hex(std::string* out_hex) {
  unsigned char buf[16];
  int fd = open("/dev/urandom", O_RDONLY);
  if (fd < 0) return false;
  size_t total = 0;
  while (total < sizeof(buf)) {
    ssize_t n = read(fd, buf + total, sizeof(buf) - total);
    if (n <= 0) {
      close(fd);
      return false;
    }
    total += static_cast<size_t>(n);
  }
  close(fd);
  static const char kHex[] = "0123456789abcdef";
  out_hex->clear();
  out_hex->reserve(32);
  for (unsigned char b : buf) {
    out_hex->push_back(kHex[(b >> 4) & 0x0F]);
    out_hex->push_back(kHex[b & 0x0F]);
  }
  return true;
}

static bool linux_wrap_identity_key(const std::string& raw_key_hex,
                                    std::string* out_ref,
                                    std::string* out_err) {
  if (!is_valid_hex_of_len(raw_key_hex, 64)) {
    *out_err = "Raw identity key must be 64 hex characters";
    return false;
  }
  if (!ensure_libsecret_loaded()) {
    *out_err = "libsecret-1.so.0 is not available on this Linux system";
    return false;
  }
  std::string slot_hex;
  if (!generate_random_slot_hex(&slot_hex)) {
    *out_err = "Failed to read random slot identifier from /dev/urandom";
    return false;
  }

  SecretSchemaPtr schema = g_libsecret.schema_new(
      kLibsecretSchemaName,
      0,  // SECRET_SCHEMA_NONE
      "application", 0,  // SECRET_SCHEMA_ATTRIBUTE_STRING
      "slot", 0,         // SECRET_SCHEMA_ATTRIBUTE_STRING
      static_cast<const char*>(nullptr));
  if (schema == nullptr) {
    *out_err = "Failed to allocate libsecret schema";
    return false;
  }

  GError* err = nullptr;
  gboolean ok = g_libsecret.password_store_sync(
      schema,
      kLibsecretDefaultCollection,
      "PeerBolt Device Identity Key",
      raw_key_hex.c_str(),
      nullptr,
      &err,
      "application", kLibsecretAppAttr,
      "slot", slot_hex.c_str(),
      static_cast<const char*>(nullptr));
  g_libsecret.schema_unref(schema);

  if (!ok) {
    *out_err = (err != nullptr && err->message != nullptr)
                   ? std::string(err->message)
                   : "Failed to store key in org.freedesktop.secrets keyring";
    if (err != nullptr) g_error_free(err);
    return false;
  }
  if (err != nullptr) g_error_free(err);

  *out_ref = std::string(kLibsecretPrefix) + slot_hex;
  return true;
}

static bool linux_unwrap_identity_key(const std::string& wrapped_ref,
                                      std::string* out_raw_hex,
                                      std::string* out_err) {
  const size_t prefix_len = std::strlen(kLibsecretPrefix);
  if (wrapped_ref.rfind(kLibsecretPrefix, 0) != 0) {
    *out_err = "Unsupported Linux wrapped identity format";
    return false;
  }
  std::string slot_hex = wrapped_ref.substr(prefix_len);
  if (!is_valid_hex_of_len(slot_hex, 32)) {
    *out_err = "Invalid Linux keyring slot identifier";
    return false;
  }
  if (!ensure_libsecret_loaded()) {
    *out_err = "libsecret-1.so.0 is not available on this Linux system";
    return false;
  }

  SecretSchemaPtr schema = g_libsecret.schema_new(
      kLibsecretSchemaName,
      0,
      "application", 0,
      "slot", 0,
      static_cast<const char*>(nullptr));
  if (schema == nullptr) {
    *out_err = "Failed to allocate libsecret schema";
    return false;
  }

  GError* err = nullptr;
  gchar* secret = g_libsecret.password_lookup_sync(
      schema,
      nullptr,
      &err,
      "application", kLibsecretAppAttr,
      "slot", slot_hex.c_str(),
      static_cast<const char*>(nullptr));
  g_libsecret.schema_unref(schema);

  if (err != nullptr) {
    *out_err = (err->message != nullptr)
                   ? std::string(err->message)
                   : "Failed to query org.freedesktop.secrets keyring";
    g_error_free(err);
    if (secret != nullptr) g_libsecret.password_free(secret);
    return false;
  }
  if (secret == nullptr) {
    *out_err = "Identity key not found in org.freedesktop.secrets keyring";
    return false;
  }

  std::string value(secret);
  g_libsecret.password_free(secret);
  if (!is_valid_hex_of_len(value, 64)) {
    *out_err = "Stored Linux keyring secret has invalid length";
    return false;
  }
  *out_raw_hex = value;
  return true;
}
}  // namespace

static void peerbolt_method_call_cb(FlMethodChannel* channel,
                                       FlMethodCall* method_call,
                                       gpointer user_data) {
  const gchar* method = fl_method_call_get_name(method_call);
  g_autoptr(FlMethodResponse) response = nullptr;

  if (strcmp(method, "startForegroundTransferService") == 0) {
    if (g_sleep_inhibit_fd < 0) {
      g_sleep_inhibit_fd = peerbolt::linux_platform::InhibitSleep();
    }
    g_autoptr(FlValue) result = fl_value_new_bool(g_sleep_inhibit_fd >= 0);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "stopForegroundTransferService") == 0) {
    if (g_sleep_inhibit_fd >= 0) {
      peerbolt::linux_platform::ReleaseSleepInhibit(g_sleep_inhibit_fd);
      g_sleep_inhibit_fd = -1;
    }
    g_autoptr(FlValue) result = fl_value_new_bool(TRUE);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "configureSystemTray") == 0) {
    FlValue* args = fl_method_call_get_args(method_call);
    bool enabled = false;
    const char* status_label = "PeerBolt — Ready";
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* en_val = fl_value_lookup_string(args, "enabled");
      if (en_val != nullptr && fl_value_get_type(en_val) == FL_VALUE_TYPE_BOOL) {
        enabled = fl_value_get_bool(en_val);
      }
      FlValue* st_val = fl_value_lookup_string(args, "statusLabel");
      if (st_val != nullptr && fl_value_get_type(st_val) == FL_VALUE_TYPE_STRING) {
        status_label = fl_value_get_string(st_val);
      }
    }
    update_linux_tray(enabled, status_label);
    if (g_tray_available && args != nullptr &&
        fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* peers_val = fl_value_lookup_string(args, "clipboardPeers");
      if (peers_val != nullptr) {
        rebuild_tray_clipboard_submenu(peers_val);
      }
    }
    g_autoptr(FlValue) result = fl_value_new_bool(g_tray_available);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "showNotification") == 0) {
    FlValue* args = fl_method_call_get_args(method_call);
    const char* title = "PeerBolt";
    const char* body = "";
    bool urgent = false;
    int dart_id = 0;
    int session_id = 0;
    std::string copy_text;
    std::vector<LinuxNotifAction> actions;
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* t_val = fl_value_lookup_string(args, "title");
      if (t_val != nullptr && fl_value_get_type(t_val) == FL_VALUE_TYPE_STRING) title = fl_value_get_string(t_val);
      FlValue* b_val = fl_value_lookup_string(args, "body");
      if (b_val != nullptr && fl_value_get_type(b_val) == FL_VALUE_TYPE_STRING) body = fl_value_get_string(b_val);
      FlValue* u_val = fl_value_lookup_string(args, "urgent");
      if (u_val != nullptr && fl_value_get_type(u_val) == FL_VALUE_TYPE_BOOL) urgent = fl_value_get_bool(u_val);
      FlValue* id_val = fl_value_lookup_string(args, "id");
      if (id_val != nullptr && fl_value_get_type(id_val) == FL_VALUE_TYPE_INT) dart_id = static_cast<int>(fl_value_get_int(id_val));
      FlValue* s_val = fl_value_lookup_string(args, "session");
      if (s_val != nullptr && fl_value_get_type(s_val) == FL_VALUE_TYPE_INT) session_id = static_cast<int>(fl_value_get_int(s_val));
      FlValue* c_val = fl_value_lookup_string(args, "copyText");
      if (c_val != nullptr && fl_value_get_type(c_val) == FL_VALUE_TYPE_STRING) copy_text = fl_value_get_string(c_val);
      FlValue* a_val = fl_value_lookup_string(args, "actions");
      if (a_val != nullptr && fl_value_get_type(a_val) == FL_VALUE_TYPE_LIST) {
        size_t n = fl_value_get_length(a_val);
        for (size_t i = 0; i < n; ++i) {
          FlValue* item = fl_value_get_list_value(a_val, i);
          if (item != nullptr && fl_value_get_type(item) == FL_VALUE_TYPE_MAP) {
            FlValue* aid = fl_value_lookup_string(item, "id");
            FlValue* lbl = fl_value_lookup_string(item, "label");
            if (aid != nullptr && lbl != nullptr &&
                fl_value_get_type(aid) == FL_VALUE_TYPE_STRING &&
                fl_value_get_type(lbl) == FL_VALUE_TYPE_STRING) {
              actions.push_back(LinuxNotifAction{fl_value_get_string(aid), fl_value_get_string(lbl)});
            }
          }
        }
      }
    }
    bool ok = show_linux_notification_ex(title, body, urgent, dart_id, session_id, actions, copy_text);
    g_autoptr(FlValue) result = fl_value_new_bool(ok);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "dismissNotification") == 0) {
    FlValue* args = fl_method_call_get_args(method_call);
    int dart_id = 0;
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* id_val = fl_value_lookup_string(args, "id");
      if (id_val != nullptr && fl_value_get_type(id_val) == FL_VALUE_TYPE_INT) dart_id = static_cast<int>(fl_value_get_int(id_val));
    }
    dismiss_linux_notification(dart_id);
    g_autoptr(FlValue) result = fl_value_new_bool(TRUE);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "isWindowFocused") == 0) {
    bool focused = g_main_window != nullptr &&
                   gtk_widget_get_visible(GTK_WIDGET(g_main_window)) &&
                   gtk_window_is_active(g_main_window);
    g_autoptr(FlValue) result = fl_value_new_bool(focused);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "bringWindowToFront") == 0) {
    show_main_window();
    g_autoptr(FlValue) result = fl_value_new_bool(TRUE);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "writeClipboardText") == 0) {
    FlValue* args = fl_method_call_get_args(method_call);
    const char* text = "";
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* t_val = fl_value_lookup_string(args, "text");
      if (t_val != nullptr && fl_value_get_type(t_val) == FL_VALUE_TYPE_STRING) {
        text = fl_value_get_string(t_val);
      }
    }
    bool ok = write_linux_clipboard_text(text);
    g_autoptr(FlValue) result = fl_value_new_bool(ok);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "writeClipboardImage") == 0) {
    FlValue* args = fl_method_call_get_args(method_call);
    const char* path = "";
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* p_val = fl_value_lookup_string(args, "path");
      if (p_val != nullptr && fl_value_get_type(p_val) == FL_VALUE_TYPE_STRING) {
        path = fl_value_get_string(p_val);
      }
    }
    bool ok = write_linux_clipboard_image(path);
    g_autoptr(FlValue) result = fl_value_new_bool(ok);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "readRichClipboard") == 0) {
    g_autoptr(FlValue) result = read_linux_rich_clipboard();
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "wrapIdentityKey") == 0) {
    FlValue* args = fl_method_call_get_args(method_call);
    std::string raw_hex;
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* k_val = fl_value_lookup_string(args, "rawKeyHex");
      if (k_val != nullptr && fl_value_get_type(k_val) == FL_VALUE_TYPE_STRING) {
        raw_hex = fl_value_get_string(k_val);
      }
    }
    std::string out_ref;
    std::string out_err;
    if (linux_wrap_identity_key(raw_hex, &out_ref, &out_err)) {
      g_autoptr(FlValue) result = fl_value_new_string(out_ref.c_str());
      response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
    } else {
      response = FL_METHOD_RESPONSE(fl_method_error_response_new(
          "LIBSECRET_WRAP_FAILED", out_err.c_str(), nullptr));
    }
  } else if (strcmp(method, "unwrapIdentityKey") == 0) {
    FlValue* args = fl_method_call_get_args(method_call);
    std::string wrapped;
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* w_val = fl_value_lookup_string(args, "wrappedHex");
      if (w_val == nullptr) w_val = fl_value_lookup_string(args, "wrappedKeyHex");
      if (w_val == nullptr) w_val = fl_value_lookup_string(args, "wrapped");
      if (w_val != nullptr && fl_value_get_type(w_val) == FL_VALUE_TYPE_STRING) {
        wrapped = fl_value_get_string(w_val);
      }
    }
    std::string out_raw;
    std::string out_err;
    if (linux_unwrap_identity_key(wrapped, &out_raw, &out_err)) {
      g_autoptr(FlValue) result = fl_value_new_string(out_raw.c_str());
      response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
    } else {
      response = FL_METHOD_RESPONSE(fl_method_error_response_new(
          "LIBSECRET_UNWRAP_FAILED", out_err.c_str(), nullptr));
    }
  } else {
    response = FL_METHOD_RESPONSE(fl_method_not_implemented_response_new());
  }

  fl_method_call_respond(method_call, response, nullptr);
}

struct _MyApplication {
  GtkApplication parent_instance;
  char** dart_entrypoint_arguments;
};

G_DEFINE_TYPE(MyApplication, my_application, GTK_TYPE_APPLICATION)

// Called when first Flutter frame received.
static void first_frame_cb(MyApplication* self, FlView* view) {
  gtk_widget_show(gtk_widget_get_toplevel(GTK_WIDGET(view)));
}

// Implements GApplication::activate.
static void my_application_activate(GApplication* application) {
  MyApplication* self = MY_APPLICATION(application);

  g_app_instance = application;
  GtkWindow* window =
      GTK_WINDOW(gtk_application_window_new(GTK_APPLICATION(application)));
  g_main_window = window;
  gtk_window_set_default_size(window, 1280, 720);
  g_signal_connect(GTK_WIDGET(window), "delete-event",
                   G_CALLBACK(on_window_delete_event), nullptr);
  g_signal_connect(GTK_WIDGET(window), "map-event",
                   G_CALLBACK(on_window_map_event), nullptr);

  // If you want to use a header bar, uncomment the following lines.
  // Header bars are commonly used in GNOME based desktop environments and
  // allow additional widgets to be added to the title bar.
  // See https://docs.gtk.org/gtk3/class.HeaderBar.html
  // GtkHeaderBar* header_bar = GTK_HEADER_BAR(gtk_header_bar_new());
  // gtk_widget_show(GTK_WIDGET(header_bar));
  // gtk_header_bar_set_show_close_button(header_bar, TRUE);
  // gtk_window_set_titlebar(window, GTK_WIDGET(header_bar));

  gtk_window_set_title(window, "PeerBolt");

  g_autoptr(FlDartProject) project = fl_dart_project_new();
  fl_dart_project_set_dart_entrypoint_arguments(
      project, self->dart_entrypoint_arguments);

  FlView* view = fl_view_new(project);
  g_fl_view = view;
  GdkRGBA background_color;
  // Background defaults to black, override it here if necessary, e.g. #00000000
  // for transparent.
  gdk_rgba_parse(&background_color, "#000000");
  fl_view_set_background_color(view, &background_color);
  gtk_widget_show(GTK_WIDGET(view));
  gtk_container_add(GTK_CONTAINER(window), GTK_WIDGET(view));

  // Show the window when Flutter renders.
  // Requires the view to be realized so we can start rendering.
  g_signal_connect_swapped(view, "first-frame", G_CALLBACK(first_frame_cb),
                           self);
  gtk_widget_realize(GTK_WIDGET(view));

  fl_register_plugins(FL_PLUGIN_REGISTRY(view));

  g_autoptr(FlStandardMethodCodec) pb_codec = fl_standard_method_codec_new();
  g_clear_object(&g_native_channel);
  g_native_channel = fl_method_channel_new(
      fl_engine_get_binary_messenger(fl_view_get_engine(view)),
      "in.premansh.peerbolt/native",
      FL_METHOD_CODEC(pb_codec));
  fl_method_channel_set_method_call_handler(
      g_native_channel, peerbolt_method_call_cb, nullptr, nullptr);

  // Desktop Drag-and-Drop (#31): accept local file and folder drops on the window
  static GtkTargetEntry drop_targets[] = {
      {const_cast<gchar*>("text/uri-list"), 0, 0},
  };
  gtk_drag_dest_set(GTK_WIDGET(view), GTK_DEST_DEFAULT_ALL, drop_targets, 1,
                    GDK_ACTION_COPY);
  g_signal_connect(GTK_WIDGET(view), "drag-motion", G_CALLBACK(on_drag_motion),
                   nullptr);
  g_signal_connect(GTK_WIDGET(view), "drag-leave", G_CALLBACK(on_drag_leave),
                   nullptr);
  g_signal_connect(GTK_WIDGET(view), "drag-data-received",
                   G_CALLBACK(on_drag_data_received), nullptr);

  gtk_widget_grab_focus(GTK_WIDGET(view));
}

// Implements GApplication::local_command_line.
static gboolean my_application_local_command_line(GApplication* application,
                                                  gchar*** arguments,
                                                  int* exit_status) {
  MyApplication* self = MY_APPLICATION(application);
  // Strip out the first argument as it is the binary name.
  self->dart_entrypoint_arguments = g_strdupv(*arguments + 1);

  g_autoptr(GError) error = nullptr;
  if (!g_application_register(application, nullptr, &error)) {
    g_warning("Failed to register: %s", error->message);
    *exit_status = 1;
    return TRUE;
  }

  g_application_activate(application);
  *exit_status = 0;

  return TRUE;
}

// Implements GApplication::startup.
static void my_application_startup(GApplication* application) {
  // MyApplication* self = MY_APPLICATION(object);

  // Perform any actions required at application startup.

  G_APPLICATION_CLASS(my_application_parent_class)->startup(application);
}

// Implements GApplication::shutdown.
static void my_application_shutdown(GApplication* application) {
  // MyApplication* self = MY_APPLICATION(object);

  // Perform any actions required at application shutdown.

  G_APPLICATION_CLASS(my_application_parent_class)->shutdown(application);
}

// Implements GObject::dispose.
static void my_application_dispose(GObject* object) {
  if (g_fn_set_status != nullptr && g_indicator != nullptr) {
    g_fn_set_status(g_indicator, kAppIndicatorStatusPassive);
  }
  g_main_window = nullptr;
  g_app_instance = nullptr;
  if (g_sleep_inhibit_fd >= 0) {
    peerbolt::linux_platform::ReleaseSleepInhibit(g_sleep_inhibit_fd);
    g_sleep_inhibit_fd = -1;
  }
  if (g_notif_bus != nullptr) {
    if (g_notif_signal_sub != 0) {
      g_dbus_connection_signal_unsubscribe(g_notif_bus, g_notif_signal_sub);
      g_notif_signal_sub = 0;
    }
    if (g_notif_closed_sub != 0) {
      g_dbus_connection_signal_unsubscribe(g_notif_bus, g_notif_closed_sub);
      g_notif_closed_sub = 0;
    }
    g_clear_object(&g_notif_bus);
  }
  g_clear_object(&g_native_channel);
  MyApplication* self = MY_APPLICATION(object);
  g_clear_pointer(&self->dart_entrypoint_arguments, g_strfreev);
  G_OBJECT_CLASS(my_application_parent_class)->dispose(object);
}

static void my_application_class_init(MyApplicationClass* klass) {
  G_APPLICATION_CLASS(klass)->activate = my_application_activate;
  G_APPLICATION_CLASS(klass)->local_command_line =
      my_application_local_command_line;
  G_APPLICATION_CLASS(klass)->startup = my_application_startup;
  G_APPLICATION_CLASS(klass)->shutdown = my_application_shutdown;
  G_OBJECT_CLASS(klass)->dispose = my_application_dispose;
}

static void my_application_init(MyApplication* self) {}

MyApplication* my_application_new() {
  // Set the program name to the application ID, which helps various systems
  // like GTK and desktop environments map this running application to its
  // corresponding .desktop file. This ensures better integration by allowing
  // the application to be recognized beyond its binary name.
  g_set_prgname(APPLICATION_ID);

  return MY_APPLICATION(g_object_new(my_application_get_type(),
                                     "application-id", APPLICATION_ID, "flags",
                                     G_APPLICATION_NON_UNIQUE, nullptr));
}
