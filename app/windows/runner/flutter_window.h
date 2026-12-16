// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#ifndef RUNNER_FLUTTER_WINDOW_H_
#define RUNNER_FLUTTER_WINDOW_H_

#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <flutter/method_channel.h>
#include <flutter/standard_method_codec.h>

#include <memory>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include "win32_window.h"
#include "windows_notifications.h"

// A window that does nothing but host a Flutter view.
class FlutterWindow : public Win32Window {
 public:
  explicit FlutterWindow(const flutter::DartProject& project);
  virtual ~FlutterWindow();

 protected:
  bool OnCreate() override;
  void OnDestroy() override;
  LRESULT MessageHandler(HWND window, UINT const message, WPARAM const wparam,
                         LPARAM const lparam) noexcept override;

 private:
  flutter::DartProject project_;

  void ConfigureSystemTray(
      bool enabled,
      const std::string& status_label,
      const std::vector<std::pair<std::string, std::string>>* clipboard_peers);
  void RemoveSystemTray();
  void ShowTrayContextMenu(HWND hwnd);
  void ShowTrayBalloonFallback(const std::string& title, const std::string& body);
  void BringToFront();
  bool IsWindowFocusedNow();

  std::unique_ptr<flutter::FlutterViewController> flutter_controller_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> native_channel_;
  std::unique_ptr<peerbolt::windows::WindowsNotificationManager> notifications_;
  bool minimize_to_tray_ = false;
  bool tray_active_ = false;
  bool force_quit_ = false;
  std::wstring tray_status_label_ = L"PeerBolt - Ready";
  std::vector<std::pair<std::string, std::string>> tray_clipboard_peers_;
  std::unordered_map<int, std::string> notif_copy_text_;
  int next_notif_id_ = 9000;
};

#endif  // RUNNER_FLUTTER_WINDOW_H_