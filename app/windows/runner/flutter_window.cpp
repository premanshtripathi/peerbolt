#include "flutter_window.h"

#include <optional>

#include "flutter/generated_plugin_registrant.h"
#include <flutter/encodable_value.h>
#include <windows.h>
#include <shellapi.h>
#include <ctime>
#include <cstring>
#include <string>
#include <vector>
#include "firewall_and_dpapi_plugin.h"
#include "resource.h"

namespace {
constexpr UINT kTrayCallbackMsg = WM_APP + 101;
constexpr UINT kTrayIconId = 1;
constexpr UINT kTrayMenuStatusId = 4001;
constexpr UINT kTrayMenuOpenId = 4002;
constexpr UINT kTrayMenuQuitId = 4003;

std::wstring Utf8ToWide(const std::string& utf8) {
  if (utf8.empty()) return {};
  int needed = MultiByteToWideChar(CP_UTF8, 0, utf8.data(),
                                   static_cast<int>(utf8.size()), nullptr, 0);
  if (needed <= 0) return {};
  std::wstring out(static_cast<size_t>(needed), L'\0');
  MultiByteToWideChar(CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()),
                      out.data(), needed);
  return out;
}

std::string WideToUtf8(const std::wstring& wide) {
  if (wide.empty()) return {};
  int size_needed = WideCharToMultiByte(
      CP_UTF8, 0, wide.data(), static_cast<int>(wide.size()),
      nullptr, 0, nullptr, nullptr);
  if (size_needed <= 0) return {};
  std::string out(static_cast<size_t>(size_needed), '\0');
  WideCharToMultiByte(
      CP_UTF8, 0, wide.data(), static_cast<int>(wide.size()),
      out.data(), size_needed, nullptr, nullptr);
  return out;
}

constexpr size_t kMaxWinClipboardImageBytes = 32 * 1024 * 1024;

std::string BuildWinClipboardImageName(const char* ext) {
  std::time_t now = std::time(nullptr);
  std::tm tm_buf{};
  localtime_s(&tm_buf, &now);
  char stamp[32];
  std::strftime(stamp, sizeof(stamp), "%Y%m%d_%H%M%S", &tm_buf);
  return std::string("Clipboard_") + stamp + ext;
}

struct ClipboardGuard {
  bool opened = false;
  explicit ClipboardGuard(HWND hwnd) { opened = OpenClipboard(hwnd) != FALSE; }
  ~ClipboardGuard() {
    if (opened) CloseClipboard();
  }
};

flutter::EncodableMap ReadWindowsRichClipboard(HWND hwnd) {
  flutter::EncodableMap out;
  ClipboardGuard guard(hwnd);
  if (!guard.opened) {
    out[flutter::EncodableValue("kind")] = flutter::EncodableValue("empty");
    return out;
  }

  // 1. Check copied files/folders (CF_HDROP)
  if (IsClipboardFormatAvailable(CF_HDROP)) {
    HANDLE hdrop = GetClipboardData(CF_HDROP);
    if (hdrop != nullptr) {
      HDROP drop = static_cast<HDROP>(GlobalLock(hdrop));
      if (drop != nullptr) {
        UINT count = DragQueryFileW(drop, 0xFFFFFFFF, nullptr, 0);
        flutter::EncodableList paths;
        for (UINT i = 0; i < count; ++i) {
          UINT len = DragQueryFileW(drop, i, nullptr, 0);
          if (len > 0) {
            std::wstring wpath(len + 1, L'\0');
            UINT written = DragQueryFileW(drop, i, wpath.data(), len + 1);
            if (written > 0) {
              wpath.resize(written);
              std::string u8 = WideToUtf8(wpath);
              if (!u8.empty()) {
                paths.push_back(flutter::EncodableValue(u8));
              }
            }
          }
        }
        GlobalUnlock(hdrop);
        if (!paths.empty()) {
          out[flutter::EncodableValue("kind")] = flutter::EncodableValue("files");
          out[flutter::EncodableValue("paths")] = flutter::EncodableValue(paths);
          return out;
        }
      }
    }
  }

  // 2a. Check raw PNG clipboard format (Snipping Tool, browsers, Office)
  UINT png_fmt = RegisterClipboardFormatW(L"PNG");
  if (png_fmt != 0 && IsClipboardFormatAvailable(png_fmt)) {
    HANDLE hmem = GetClipboardData(png_fmt);
    if (hmem != nullptr) {
      SIZE_T sz = GlobalSize(hmem);
      const void* ptr = GlobalLock(hmem);
      if (ptr != nullptr && sz > 0 && sz <= kMaxWinClipboardImageBytes) {
        std::vector<uint8_t> bytes(
            static_cast<const uint8_t*>(ptr),
            static_cast<const uint8_t*>(ptr) + sz);
        GlobalUnlock(hmem);
        out[flutter::EncodableValue("kind")] = flutter::EncodableValue("image");
        out[flutter::EncodableValue("mime")] = flutter::EncodableValue("image/png");
        out[flutter::EncodableValue("name")] =
            flutter::EncodableValue(BuildWinClipboardImageName(".png"));
        out[flutter::EncodableValue("bytes")] = flutter::EncodableValue(bytes);
        return out;
      }
      if (ptr != nullptr) GlobalUnlock(hmem);
    }
  }

  // 2b. Check standard Win32 CF_DIB bitmap -> wrap with BITMAPFILEHEADER in RAM
  if (IsClipboardFormatAvailable(CF_DIB)) {
    HANDLE hmem = GetClipboardData(CF_DIB);
    if (hmem != nullptr) {
      SIZE_T dib_sz = GlobalSize(hmem);
      const void* ptr = GlobalLock(hmem);
      if (ptr != nullptr && dib_sz >= sizeof(BITMAPINFOHEADER) &&
          dib_sz + sizeof(BITMAPFILEHEADER) <= kMaxWinClipboardImageBytes) {
        const auto* bih = static_cast<const BITMAPINFOHEADER*>(ptr);
        DWORD color_table_bytes = 0;
        if (bih->biBitCount <= 8) {
          DWORD colors = bih->biClrUsed > 0 ? bih->biClrUsed : (1u << bih->biBitCount);
          color_table_bytes = colors * sizeof(RGBQUAD);
        } else if (bih->biCompression == BI_BITFIELDS) {
          color_table_bytes = 3 * sizeof(DWORD);
        }
        BITMAPFILEHEADER bfh{};
        bfh.bfType = 0x4D42;  // 'BM'
        bfh.bfSize = static_cast<DWORD>(sizeof(BITMAPFILEHEADER) + dib_sz);
        bfh.bfOffBits = static_cast<DWORD>(
            sizeof(BITMAPFILEHEADER) + bih->biSize + color_table_bytes);

        std::vector<uint8_t> bmp(sizeof(BITMAPFILEHEADER) + dib_sz);
        std::memcpy(bmp.data(), &bfh, sizeof(BITMAPFILEHEADER));
        std::memcpy(bmp.data() + sizeof(BITMAPFILEHEADER), ptr, dib_sz);
        GlobalUnlock(hmem);

        out[flutter::EncodableValue("kind")] = flutter::EncodableValue("image");
        out[flutter::EncodableValue("mime")] = flutter::EncodableValue("image/bmp");
        out[flutter::EncodableValue("name")] =
            flutter::EncodableValue(BuildWinClipboardImageName(".bmp"));
        out[flutter::EncodableValue("bytes")] = flutter::EncodableValue(bmp);
        return out;
      }
      if (ptr != nullptr) GlobalUnlock(hmem);
    }
  }

  // 3. Fallback to plain Unicode text
  if (IsClipboardFormatAvailable(CF_UNICODETEXT)) {
    HANDLE hmem = GetClipboardData(CF_UNICODETEXT);
    if (hmem != nullptr) {
      const wchar_t* wptr = static_cast<const wchar_t*>(GlobalLock(hmem));
      if (wptr != nullptr) {
        std::wstring wstr(wptr);
        GlobalUnlock(hmem);
        std::string u8 = WideToUtf8(wstr);
        if (!u8.empty()) {
          out[flutter::EncodableValue("kind")] = flutter::EncodableValue("text");
          out[flutter::EncodableValue("text")] = flutter::EncodableValue(u8);
          return out;
        }
      }
    }
  }

  out[flutter::EncodableValue("kind")] = flutter::EncodableValue("empty");
  return out;
}
}  // namespace

FlutterWindow::FlutterWindow(const flutter::DartProject& project)
    : project_(project) {}

FlutterWindow::~FlutterWindow() {}

bool FlutterWindow::OnCreate() {
  if (!Win32Window::OnCreate()) {
    return false;
  }

  RECT frame = GetClientArea();

  // The size here must match the window dimensions to avoid unnecessary surface
  // creation / destruction in the startup path.
  flutter_controller_ = std::make_unique<flutter::FlutterViewController>(
      frame.right - frame.left, frame.bottom - frame.top, project_);
  // Ensure that basic setup of the controller was successful.
  if (!flutter_controller_->engine() || !flutter_controller_->view()) {
    return false;
  }
  RegisterPlugins(flutter_controller_->engine());

  native_channel_ = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      flutter_controller_->engine()->messenger(),
      "dev.secureshare/native",
      &flutter::StandardMethodCodec::GetInstance());
  native_channel_->SetMethodCallHandler(
      [this](const flutter::MethodCall<flutter::EncodableValue>& call,
             std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
        const std::string& method = call.method_name();
        if (method == "checkAndFixFirewallRules") {
          bool ok = secureshare::windows::CheckFirewallRulesExist();
          if (!ok) {
            wchar_t exe_buf[MAX_PATH] = {0};
            DWORD len = GetModuleFileNameW(nullptr, exe_buf, MAX_PATH);
            if (len > 0) {
              ok = secureshare::windows::AddScopedFirewallRulesCom(std::wstring(exe_buf, len));
            }
          }
          result->Success(flutter::EncodableValue(ok));
        } else if (method == "wrapIdentityKey") {
          const auto* args = std::get_if<flutter::EncodableMap>(call.arguments());
          std::string raw_hex;
          if (args) {
            auto it = args->find(flutter::EncodableValue("rawKeyHex"));
            if (it != args->end()) {
              if (const auto* s = std::get_if<std::string>(&it->second)) {
                raw_hex = *s;
              }
            }
          }
          std::string wrapped = secureshare::windows::DpapiWrapHex(raw_hex);
          if (wrapped.empty()) {
            result->Success();
          } else {
            result->Success(flutter::EncodableValue(wrapped));
          }
        } else if (method == "unwrapIdentityKey") {
          const auto* args = std::get_if<flutter::EncodableMap>(call.arguments());
          std::string wrapped_hex;
          if (args) {
            auto it = args->find(flutter::EncodableValue("wrappedHex"));
            if (it != args->end()) {
              if (const auto* s = std::get_if<std::string>(&it->second)) {
                wrapped_hex = *s;
              }
            }
          }
          std::string raw = secureshare::windows::DpapiUnwrapHex(wrapped_hex);
          if (raw.empty()) {
            result->Success();
          } else {
            result->Success(flutter::EncodableValue(raw));
          }
        } else if (method == "startForegroundTransferService") {
          secureshare::windows::SetTransferPowerLock(true);
          result->Success(flutter::EncodableValue(true));
        } else if (method == "stopForegroundTransferService") {
          secureshare::windows::SetTransferPowerLock(false);
          result->Success(flutter::EncodableValue(true));
        } else if (method == "configureSystemTray") {
          bool enabled = false;
          std::string status = "SecureShare - Ready";
          if (const auto* args = std::get_if<flutter::EncodableMap>(call.arguments())) {
            auto en_it = args->find(flutter::EncodableValue("enabled"));
            if (en_it != args->end()) {
              if (const auto* b = std::get_if<bool>(&en_it->second)) {
                enabled = *b;
              }
            }
            auto st_it = args->find(flutter::EncodableValue("statusLabel"));
            if (st_it != args->end()) {
              if (const auto* s = std::get_if<std::string>(&st_it->second)) {
                status = *s;
              }
            }
          }
          ConfigureSystemTray(enabled, status);
          result->Success(flutter::EncodableValue(tray_active_));
        } else if (method == "bringWindowToFront") {
          BringToFront();
          result->Success(flutter::EncodableValue(true));
        } else if (method == "readRichClipboard") {
          result->Success(flutter::EncodableValue(ReadWindowsRichClipboard(GetHandle())));
        } else {
          result->NotImplemented();
        }
      });
  SetChildContent(flutter_controller_->view()->GetNativeWindow());
  // Enable native Win32 drag-and-drop (#31)
  DragAcceptFiles(GetHandle(), TRUE);

  flutter_controller_->engine()->SetNextFrameCallback([&]() {
    this->Show();
  });

  // Flutter can complete the first frame before the "show window" callback is
  // registered. The following call ensures a frame is pending to ensure the
  // window is shown. It is a no-op if the first frame hasn't completed yet.
  flutter_controller_->ForceRedraw();

  return true;
}

void FlutterWindow::ConfigureSystemTray(bool enabled,
                                        const std::string& status_label) {
  minimize_to_tray_ = enabled;
  if (!status_label.empty()) {
    tray_status_label_ = Utf8ToWide(status_label);
  }
  HWND hwnd = GetHandle();
  if (!hwnd) return;

  if (!enabled) {
    RemoveSystemTray();
    return;
  }

  NOTIFYICONDATAW nid{};
  nid.cbSize = sizeof(NOTIFYICONDATAW);
  nid.hWnd = hwnd;
  nid.uID = kTrayIconId;
  nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
  nid.uCallbackMessage = kTrayCallbackMsg;
  nid.hIcon = LoadIcon(GetModuleHandle(nullptr), MAKEINTRESOURCE(IDI_APP_ICON));
  if (!nid.hIcon) {
    nid.hIcon = LoadIcon(nullptr, IDI_APPLICATION);
  }
  wcsncpy_s(nid.szTip, _countof(nid.szTip), tray_status_label_.c_str(), _TRUNCATE);

  if (tray_active_) {
    Shell_NotifyIconW(NIM_MODIFY, &nid);
  } else {
    tray_active_ = Shell_NotifyIconW(NIM_ADD, &nid) == TRUE;
  }
}

void FlutterWindow::RemoveSystemTray() {
  if (!tray_active_) return;
  HWND hwnd = GetHandle();
  if (hwnd) {
    NOTIFYICONDATAW nid{};
    nid.cbSize = sizeof(NOTIFYICONDATAW);
    nid.hWnd = hwnd;
    nid.uID = kTrayIconId;
    Shell_NotifyIconW(NIM_DELETE, &nid);
  }
  tray_active_ = false;
}

void FlutterWindow::BringToFront() {
  HWND hwnd = GetHandle();
  if (!hwnd) return;
  ShowWindow(hwnd, SW_SHOW);
  ShowWindow(hwnd, SW_RESTORE);
  SetForegroundWindow(hwnd);
}

void FlutterWindow::ShowTrayContextMenu(HWND hwnd) {
  HMENU menu = CreatePopupMenu();
  if (!menu) return;
  AppendMenuW(menu, MF_STRING | MF_GRAYED, kTrayMenuStatusId,
              tray_status_label_.c_str());
  AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
  AppendMenuW(menu, MF_STRING, kTrayMenuOpenId, L"Open SecureShare");
  AppendMenuW(menu, MF_STRING, kTrayMenuQuitId, L"Quit SecureShare");

  POINT pt;
  GetCursorPos(&pt);
  SetForegroundWindow(hwnd);
  UINT cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y,
                            0, hwnd, nullptr);
  DestroyMenu(menu);
  if (cmd == kTrayMenuOpenId) {
    BringToFront();
  } else if (cmd == kTrayMenuQuitId) {
    force_quit_ = true;
    RemoveSystemTray();
    PostMessage(hwnd, WM_CLOSE, 0, 0);
  }
}

void FlutterWindow::OnDestroy() {
  RemoveSystemTray();
  DragAcceptFiles(GetHandle(), FALSE);
  secureshare::windows::SetTransferPowerLock(false);
  native_channel_.reset();
  if (flutter_controller_) {
    flutter_controller_ = nullptr;
  }

  Win32Window::OnDestroy();
}

LRESULT
FlutterWindow::MessageHandler(HWND hwnd, UINT const message,
                              WPARAM const wparam,
                              LPARAM const lparam) noexcept {
  // Give Flutter, including plugins, an opportunity to handle window messages.
  if (flutter_controller_) {
    std::optional<LRESULT> result =
        flutter_controller_->HandleTopLevelWindowProc(hwnd, message, wparam,
                                                      lparam);
    if (result) {
      return *result;
    }
  }

  switch (message) {
    case WM_CLOSE:
      if (!force_quit_ && minimize_to_tray_ && tray_active_) {
        ShowWindow(window, SW_HIDE);
        return 0;
      }
      break;
    case kTrayCallbackMsg:
      if (lparam == WM_LBUTTONUP || lparam == WM_LBUTTONDBLCLK) {
        BringToFront();
      } else if (lparam == WM_RBUTTONUP || lparam == WM_CONTEXTMENU) {
        ShowTrayContextMenu(window);
      }
      return 0;
    case WM_FONTCHANGE:
      flutter_controller_->engine()->ReloadSystemFonts();
      break;
    case WM_DROPFILES: {
      HDROP hdrop = reinterpret_cast<HDROP>(wparam);
      UINT count = DragQueryFileW(hdrop, 0xFFFFFFFF, nullptr, 0);
      flutter::EncodableList paths;
      for (UINT i = 0; i < count; ++i) {
        UINT len = DragQueryFileW(hdrop, i, nullptr, 0);
        if (len > 0) {
          std::wstring buf(len, L'\0');
          if (DragQueryFileW(hdrop, i, buf.data(), len + 1) > 0) {
            std::string utf8 = WideToUtf8(buf);
            if (!utf8.empty()) {
              paths.push_back(flutter::EncodableValue(utf8));
            }
          }
        }
      }
      DragFinish(hdrop);
      if (!paths.empty() && native_channel_) {
        flutter::EncodableMap payload;
        payload[flutter::EncodableValue("paths")] = flutter::EncodableValue(paths);
        native_channel_->InvokeMethod(
            "onSharedContent",
            std::make_unique<flutter::EncodableValue>(payload));
      }
      return 0;
    }
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
