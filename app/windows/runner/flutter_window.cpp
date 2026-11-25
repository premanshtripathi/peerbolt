#include "flutter_window.h"

#include <optional>

#include "flutter/generated_plugin_registrant.h"
#include <flutter/encodable_value.h>
#include <windows.h>
#include "firewall_and_dpapi_plugin.h"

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
      [](const flutter::MethodCall<flutter::EncodableValue>& call,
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
        } else {
          result->NotImplemented();
        }
      });
  SetChildContent(flutter_controller_->view()->GetNativeWindow());

  flutter_controller_->engine()->SetNextFrameCallback([&]() {
    this->Show();
  });

  // Flutter can complete the first frame before the "show window" callback is
  // registered. The following call ensures a frame is pending to ensure the
  // window is shown. It is a no-op if the first frame hasn't completed yet.
  flutter_controller_->ForceRedraw();

  return true;
}

void FlutterWindow::OnDestroy() {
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
    case WM_FONTCHANGE:
      flutter_controller_->engine()->ReloadSystemFonts();
      break;
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
