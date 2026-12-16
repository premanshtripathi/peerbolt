// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#include "windows_notifications.h"

#pragma warning(push, 0)
#include <knownfolders.h>
#include <objidl.h>
#include <propidl.h>
#include <roapi.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <windows.data.xml.dom.h>
#include <windows.foundation.h>
#include <windows.ui.notifications.h>
#include <winstring.h>
#include <wrl/client.h>
#include <wrl/event.h>
#pragma warning(pop)

#include <charconv>
#include <cwchar>
#include <mutex>
#include <unordered_map>

namespace peerbolt::windows {

namespace {

constexpr wchar_t kAppUserModelId[] = L"in.premansh.peerbolt";
constexpr wchar_t kToastGroup[] = L"peerbolt";

std::wstring Utf8ToWideLocal(const std::string& utf8) {
  if (utf8.empty()) return std::wstring();
  int len = MultiByteToWideChar(CP_UTF8, 0, utf8.data(),
                                static_cast<int>(utf8.size()), nullptr, 0);
  if (len <= 0) return std::wstring();
  std::wstring out(static_cast<size_t>(len), L'\0');
  MultiByteToWideChar(CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()),
                      out.data(), len);
  return out;
}

std::string WideToUtf8Local(const std::wstring& wide) {
  if (wide.empty()) return std::string();
  int len = WideCharToMultiByte(CP_UTF8, 0, wide.data(),
                                static_cast<int>(wide.size()), nullptr, 0,
                                nullptr, nullptr);
  if (len <= 0) return std::string();
  std::string out(static_cast<size_t>(len), '\0');
  WideCharToMultiByte(CP_UTF8, 0, wide.data(), static_cast<int>(wide.size()),
                      out.data(), len, nullptr, nullptr);
  return out;
}

std::wstring EscapeXml(const std::wstring& s) {
  std::wstring out;
  out.reserve(s.size() + 16);
  for (wchar_t c : s) {
    switch (c) {
      case L'&': out += L"&amp;"; break;
      case L'<': out += L"&lt;"; break;
      case L'>': out += L"&gt;"; break;
      case L'"': out += L"&quot;"; break;
      case L'\'': out += L"&apos;"; break;
      default: out.push_back(c); break;
    }
  }
  return out;
}

class ScopedHString {
 public:
  explicit ScopedHString(const wchar_t* s) {
    if (s) {
      WindowsCreateString(s, static_cast<UINT32>(std::wcslen(s)), &hstr_);
    }
  }
  explicit ScopedHString(const std::wstring& s) {
    WindowsCreateString(s.c_str(), static_cast<UINT32>(s.size()), &hstr_);
  }
  ~ScopedHString() {
    if (hstr_) WindowsDeleteString(hstr_);
  }
  HSTRING Get() const { return hstr_; }

 private:
  HSTRING hstr_ = nullptr;
};

void RegisterAumidInRegistry() {
  HKEY hkey = nullptr;
  const std::wstring subkey =
      std::wstring(L"Software\\Classes\\AppUserModelId\\") + kAppUserModelId;
  if (RegCreateKeyExW(HKEY_CURRENT_USER, subkey.c_str(), 0, nullptr, 0,
                      KEY_WRITE, nullptr, &hkey, nullptr) != ERROR_SUCCESS) {
    return;
  }
  const wchar_t display_name[] = L"PeerBolt";
  RegSetValueExW(hkey, L"DisplayName", 0, REG_SZ,
                 reinterpret_cast<const BYTE*>(display_name),
                 static_cast<DWORD>(sizeof(display_name)));
  RegCloseKey(hkey);
}

void EnsureStartMenuShortcut() {
  ::SetCurrentProcessExplicitAppUserModelID(kAppUserModelId);
  RegisterAumidInRegistry();
  PWSTR programs_dir = nullptr;
  if (FAILED(SHGetKnownFolderPath(FOLDERID_Programs, 0, nullptr, &programs_dir)) ||
      !programs_dir) {
    return;
  }
  std::wstring lnk_path = std::wstring(programs_dir) + L"\\PeerBolt.lnk";
  CoTaskMemFree(programs_dir);

  wchar_t exe_path[MAX_PATH] = {0};
  DWORD exe_len = GetModuleFileNameW(nullptr, exe_path, MAX_PATH);
  if (exe_len == 0 || exe_len >= MAX_PATH) return;

  Microsoft::WRL::ComPtr<IShellLinkW> shell_link;
  if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER,
                              IID_PPV_ARGS(&shell_link)))) {
    return;
  }
  shell_link->SetPath(exe_path);
  shell_link->SetDescription(L"PeerBolt");

  Microsoft::WRL::ComPtr<IPropertyStore> prop_store;
  if (SUCCEEDED(shell_link.As(&prop_store))) {
    PROPERTYKEY pkey_aumid = {
        {0x9F4C2855, 0x9F79, 0x4B39,
         {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}},
        5};
    PROPVARIANT pv;
    PropVariantInit(&pv);
    const size_t bytes = (std::wcslen(kAppUserModelId) + 1) * sizeof(wchar_t);
    auto* buf = static_cast<wchar_t*>(CoTaskMemAlloc(bytes));
    if (buf) {
      wcscpy_s(buf, std::wcslen(kAppUserModelId) + 1, kAppUserModelId);
      pv.vt = VT_LPWSTR;
      pv.pwszVal = buf;
      prop_store->SetValue(pkey_aumid, pv);
      PropVariantClear(&pv);
      prop_store->Commit();
    }
  }

  Microsoft::WRL::ComPtr<IPersistFile> persist_file;
  if (SUCCEEDED(shell_link.As(&persist_file))) {
    persist_file->Save(lnk_path.c_str(), TRUE);
  }
}

bool TryParseInt(const std::string& raw, int& out) {
  if (raw.empty()) return false;
  int parsed = 0;
  const char* begin = raw.data();
  const char* end = begin + raw.size();
  const auto res = std::from_chars(begin, end, parsed);
  if (res.ec != std::errc{} || res.ptr != end) return false;
  out = parsed;
  return true;
}

void ParseToastArgs(const std::string& raw,
                    std::string& action_id,
                    int& session,
                    int& notif_id) {
  size_t pos = 0;
  bool first = true;
  while (pos <= raw.size()) {
    size_t bar = raw.find('|', pos);
    std::string part =
        (bar == std::string::npos) ? raw.substr(pos) : raw.substr(pos, bar - pos);
    if (first) {
      if (!part.empty()) action_id = part;
      first = false;
    } else if (part.rfind("session=", 0) == 0) {
      TryParseInt(part.substr(8), session);
    } else if (part.rfind("id=", 0) == 0) {
      TryParseInt(part.substr(3), notif_id);
    }
    if (bar == std::string::npos) break;
    pos = bar + 1;
  }
}

}  // namespace

struct WindowsNotificationManager::Impl {
  std::mutex mu;
  bool shortcut_ready = false;
  ToastActivatedCallback callback;
  std::unordered_map<int,
                     Microsoft::WRL::ComPtr<
                         ABI::Windows::UI::Notifications::IToastNotification>>
      active_toasts;
};

WindowsNotificationManager::WindowsNotificationManager()
    : impl_(std::make_unique<Impl>()) {}

WindowsNotificationManager::~WindowsNotificationManager() { Shutdown(); }

void WindowsNotificationManager::Initialize(ToastActivatedCallback callback) {
  std::lock_guard<std::mutex> lock(impl_->mu);
  impl_->callback = std::move(callback);
  if (!impl_->shortcut_ready) {
    EnsureStartMenuShortcut();
    impl_->shortcut_ready = true;
  }
}

void WindowsNotificationManager::Shutdown() {
  if (!impl_) return;
  std::lock_guard<std::mutex> lock(impl_->mu);
  impl_->callback = nullptr;
  impl_->active_toasts.clear();
}

bool WindowsNotificationManager::ShowToast(
    int notif_id,
    int session,
    const std::string& title,
    const std::string& body,
    bool urgent,
    const std::vector<ToastAction>& actions) {
  using ABI::Windows::Data::Xml::Dom::IXmlDocument;
  using ABI::Windows::Data::Xml::Dom::IXmlDocumentIO;
  using ABI::Windows::Foundation::ITypedEventHandler;
  using ABI::Windows::UI::Notifications::IToastActivatedEventArgs;
  using ABI::Windows::UI::Notifications::IToastNotification;
  using ABI::Windows::UI::Notifications::IToastNotification2;
  using ABI::Windows::UI::Notifications::IToastNotificationFactory;
  using ABI::Windows::UI::Notifications::IToastNotificationManagerStatics;
  using ABI::Windows::UI::Notifications::IToastNotifier;
  using ABI::Windows::UI::Notifications::ToastNotification;
  using Microsoft::WRL::Callback;
  using Microsoft::WRL::ComPtr;

  {
    std::lock_guard<std::mutex> lock(impl_->mu);
    if (!impl_->shortcut_ready) {
      EnsureStartMenuShortcut();
      impl_->shortcut_ready = true;
    }
  }

  std::wstring launch = L"open|session=" + std::to_wstring(session) + L"|id=" +
                        std::to_wstring(notif_id);
  std::wstring xml = L"<toast launch=\"" + EscapeXml(launch) + L"\"";
  if (urgent) {
    xml += L" duration=\"long\"";
  }
  xml += L"><visual><binding template=\"ToastGeneric\"><text>" +
         EscapeXml(Utf8ToWideLocal(title)) + L"</text><text>" +
         EscapeXml(Utf8ToWideLocal(body)) + L"</text></binding></visual>";
  if (!actions.empty()) {
    xml += L"<actions>";
    for (const auto& act : actions) {
      std::wstring arg = Utf8ToWideLocal(act.id) + L"|session=" +
                         std::to_wstring(session) + L"|id=" +
                         std::to_wstring(notif_id);
      xml += L"<action content=\"" + EscapeXml(Utf8ToWideLocal(act.label)) +
             L"\" arguments=\"" + EscapeXml(arg) +
             L"\" activationType=\"foreground\"/>";
    }
    xml += L"</actions>";
  }
  xml += L"</toast>";

  ComPtr<IInspectable> xml_insp;
  if (FAILED(RoActivateInstance(
          ScopedHString(RuntimeClass_Windows_Data_Xml_Dom_XmlDocument).Get(),
          &xml_insp))) {
    return false;
  }
  ComPtr<IXmlDocument> xml_doc;
  ComPtr<IXmlDocumentIO> xml_io;
  if (FAILED(xml_insp.As(&xml_doc)) || FAILED(xml_doc.As(&xml_io))) {
    return false;
  }
  if (FAILED(xml_io->LoadXml(ScopedHString(xml).Get()))) {
    return false;
  }

  ComPtr<IToastNotificationFactory> toast_factory;
  if (FAILED(RoGetActivationFactory(
          ScopedHString(RuntimeClass_Windows_UI_Notifications_ToastNotification)
              .Get(),
          IID_PPV_ARGS(&toast_factory)))) {
    return false;
  }

  ComPtr<IToastNotification> toast;
  if (FAILED(toast_factory->CreateToastNotification(xml_doc.Get(), &toast))) {
    return false;
  }

  ComPtr<IToastNotification2> toast2;
  if (SUCCEEDED(toast.As(&toast2))) {
    std::wstring tag = L"pb_" + std::to_wstring(notif_id);
    toast2->put_Tag(ScopedHString(tag).Get());
    toast2->put_Group(ScopedHString(kToastGroup).Get());
  }

  auto weak_impl = impl_.get();
  auto handler = Callback<ITypedEventHandler<ToastNotification*, IInspectable*>>(
      [weak_impl, notif_id, session](IToastNotification* /*sender*/,
                                     IInspectable* args) -> HRESULT {
        if (!weak_impl) return S_OK;
        std::string action_id = "open";
        int parsed_session = session;
        int parsed_id = notif_id;
        if (args) {
          ComPtr<IToastActivatedEventArgs> act_args;
          if (SUCCEEDED(args->QueryInterface(IID_PPV_ARGS(&act_args)))) {
            HSTRING raw = nullptr;
            if (SUCCEEDED(act_args->get_Arguments(&raw)) && raw) {
              UINT32 len = 0;
              const wchar_t* buf = WindowsGetStringRawBuffer(raw, &len);
              if (buf && len > 0) {
                ParseToastArgs(WideToUtf8Local(std::wstring(buf, len)),
                               action_id, parsed_session, parsed_id);
              }
              WindowsDeleteString(raw);
            }
          }
        }
        ToastActivatedCallback cb_copy;
        {
          std::lock_guard<std::mutex> lock(weak_impl->mu);
          cb_copy = weak_impl->callback;
          weak_impl->active_toasts.erase(parsed_id);
        }
        if (cb_copy) {
          cb_copy(action_id, parsed_session, parsed_id);
        }
        return S_OK;
      });
  EventRegistrationToken token{};
  toast->add_Activated(handler.Get(), &token);

  ComPtr<IToastNotificationManagerStatics> mgr;
  if (FAILED(RoGetActivationFactory(
          ScopedHString(
              RuntimeClass_Windows_UI_Notifications_ToastNotificationManager)
              .Get(),
          IID_PPV_ARGS(&mgr)))) {
    return false;
  }
  ComPtr<IToastNotifier> notifier;
  if (FAILED(mgr->CreateToastNotifierWithId(ScopedHString(kAppUserModelId).Get(),
                                            &notifier))) {
    return false;
  }

  {
    std::lock_guard<std::mutex> lock(impl_->mu);
    impl_->active_toasts[notif_id] = toast;
  }

  if (FAILED(notifier->Show(toast.Get()))) {
    std::lock_guard<std::mutex> lock(impl_->mu);
    impl_->active_toasts.erase(notif_id);
    return false;
  }
  return true;
}

void WindowsNotificationManager::DismissToast(int notif_id) {
  if (!impl_) return;
  using ABI::Windows::UI::Notifications::IToastNotificationHistory;
  using ABI::Windows::UI::Notifications::IToastNotificationManagerStatics2;
  using Microsoft::WRL::ComPtr;

  {
    std::lock_guard<std::mutex> lock(impl_->mu);
    impl_->active_toasts.erase(notif_id);
  }

  ComPtr<IToastNotificationManagerStatics2> mgr2;
  if (FAILED(RoGetActivationFactory(
          ScopedHString(
              RuntimeClass_Windows_UI_Notifications_ToastNotificationManager)
              .Get(),
          IID_PPV_ARGS(&mgr2)))) {
    return;
  }
  ComPtr<IToastNotificationHistory> history;
  if (SUCCEEDED(mgr2->get_History(&history)) && history) {
    std::wstring tag = L"pb_" + std::to_wstring(notif_id);
    history->RemoveGroupedTagWithId(ScopedHString(tag).Get(),
                                    ScopedHString(kToastGroup).Get(),
                                    ScopedHString(kAppUserModelId).Get());
  }
}

bool WindowsNotificationManager::CopyUtf8ToClipboard(HWND hwnd,
                                                     const std::string& utf8) {
  std::wstring wide = Utf8ToWideLocal(utf8);
  if (wide.empty()) return false;
  if (!OpenClipboard(hwnd)) return false;
  EmptyClipboard();
  const size_t bytes = (wide.size() + 1) * sizeof(wchar_t);
  HGLOBAL hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
  if (!hmem) {
    CloseClipboard();
    return false;
  }
  void* dst = GlobalLock(hmem);
  if (dst) {
    memcpy(dst, wide.c_str(), bytes);
    GlobalUnlock(hmem);
    SetClipboardData(CF_UNICODETEXT, hmem);
  } else {
    GlobalFree(hmem);
  }
  CloseClipboard();
  return true;
}

}  // namespace peerbolt::windows