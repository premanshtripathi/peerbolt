// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <windows.h>
#include <roapi.h>
#include <shobjidl.h>

#include "flutter_window.h"
#include "utils.h"

int APIENTRY wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE prev,
                      _In_ wchar_t *command_line, _In_ int show_command) {
  // Attach to console when present (e.g., 'flutter run') or create a
  // new console when running with a debugger.
  if (!::AttachConsole(ATTACH_PARENT_PROCESS) && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
  }

  // Bind explicit AUMID and initialize WinRT/COM STA for Action Center Toasts.
  ::SetCurrentProcessExplicitAppUserModelID(L"in.premansh.peerbolt");
  const HRESULT ro_hr = ::RoInitialize(RO_INIT_SINGLETHREADED);
  const bool ro_inited = SUCCEEDED(ro_hr);
  if (!ro_inited) {
    ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  }

  flutter::DartProject project(L"data");
  // Keep Dart UI isolate on a separate thread to avoid the Windows high-refresh-rate
  // (120-165 Hz) merged-thread animation regression.
  project.set_ui_thread_policy(flutter::UIThreadPolicy::RunOnSeparateThread);

  std::vector<std::string> command_line_arguments =
      GetCommandLineArguments();

  project.set_dart_entrypoint_arguments(std::move(command_line_arguments));

  FlutterWindow window(project);
  Win32Window::Point origin(10, 10);
  Win32Window::Size size(1280, 720);
  if (!window.Create(L"PeerBolt", origin, size)) {
    return EXIT_FAILURE;
  }
  window.SetQuitOnClose(true);

  ::MSG msg;
  while (::GetMessage(&msg, nullptr, 0, 0)) {
    ::TranslateMessage(&msg);
    ::DispatchMessage(&msg);
  }

  if (ro_inited) {
    ::RoUninitialize();
  } else {
    ::CoUninitialize();
  }
  return EXIT_SUCCESS;
}
