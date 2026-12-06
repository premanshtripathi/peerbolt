#ifndef RUNNER_WINDOWS_NOTIFICATIONS_H_
#define RUNNER_WINDOWS_NOTIFICATIONS_H_

#include <windows.h>

#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace secureshare::windows {

struct ToastAction {
  std::string id;
  std::string label;
};

using ToastActivatedCallback =
    std::function<void(const std::string& action_id, int session, int notif_id)>;

class WindowsNotificationManager {
 public:
  WindowsNotificationManager();
  ~WindowsNotificationManager();

  void Initialize(ToastActivatedCallback callback);
  void Shutdown();

  bool ShowToast(int notif_id,
                 int session,
                 const std::string& title,
                 const std::string& body,
                 bool urgent,
                 const std::vector<ToastAction>& actions);
  void DismissToast(int notif_id);

  static bool CopyUtf8ToClipboard(HWND hwnd, const std::string& utf8);

 private:
  struct Impl;
  std::unique_ptr<Impl> impl_;
};

}  // namespace secureshare::windows

#endif  // RUNNER_WINDOWS_NOTIFICATIONS_H_