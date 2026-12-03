#include "my_application.h"

#include <flutter_linux/flutter_linux.h>

#include "flutter/generated_plugin_registrant.h"
#include "../linux_platform_plugin.h"
#include <cstring>

static int g_sleep_inhibit_fd = -1;
static FlMethodChannel* g_native_channel = nullptr;
static gboolean g_is_drag_hovering = FALSE;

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

static void secureshare_method_call_cb(FlMethodChannel* channel,
                                       FlMethodCall* method_call,
                                       gpointer user_data) {
  const gchar* method = fl_method_call_get_name(method_call);
  g_autoptr(FlMethodResponse) response = nullptr;

  if (strcmp(method, "startForegroundTransferService") == 0) {
    if (g_sleep_inhibit_fd < 0) {
      g_sleep_inhibit_fd = secureshare::linux_platform::InhibitSleep();
    }
    g_autoptr(FlValue) result = fl_value_new_bool(g_sleep_inhibit_fd >= 0);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
  } else if (strcmp(method, "stopForegroundTransferService") == 0) {
    if (g_sleep_inhibit_fd >= 0) {
      secureshare::linux_platform::ReleaseSleepInhibit(g_sleep_inhibit_fd);
      g_sleep_inhibit_fd = -1;
    }
    g_autoptr(FlValue) result = fl_value_new_bool(TRUE);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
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

  GtkWindow* window =
      GTK_WINDOW(gtk_application_window_new(GTK_APPLICATION(application)));
  gtk_window_set_default_size(window, 1280, 720);

  // If you want to use a header bar, uncomment the following lines.
  // Header bars are commonly used in GNOME based desktop environments and
  // allow additional widgets to be added to the title bar.
  // See https://docs.gtk.org/gtk3/class.HeaderBar.html
  // GtkHeaderBar* header_bar = GTK_HEADER_BAR(gtk_header_bar_new());
  // gtk_widget_show(GTK_WIDGET(header_bar));
  // gtk_header_bar_set_show_close_button(header_bar, TRUE);
  // gtk_window_set_titlebar(window, GTK_WIDGET(header_bar));

  gtk_window_set_title(window, "secureshare");

  g_autoptr(FlDartProject) project = fl_dart_project_new();
  fl_dart_project_set_dart_entrypoint_arguments(
      project, self->dart_entrypoint_arguments);

  FlView* view = fl_view_new(project);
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

  g_autoptr(FlStandardMethodCodec) ss_codec = fl_standard_method_codec_new();
  g_clear_object(&g_native_channel);
  g_native_channel = fl_method_channel_new(
      fl_engine_get_binary_messenger(fl_view_get_engine(view)),
      "dev.secureshare/native",
      FL_METHOD_CODEC(ss_codec));
  fl_method_channel_set_method_call_handler(
      g_native_channel, secureshare_method_call_cb, nullptr, nullptr);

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
  if (g_sleep_inhibit_fd >= 0) {
    secureshare::linux_platform::ReleaseSleepInhibit(g_sleep_inhibit_fd);
    g_sleep_inhibit_fd = -1;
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
