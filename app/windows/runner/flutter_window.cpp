// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#include "flutter_window.h"
#include <wincodec.h>
#include <fstream>
#include <cctype>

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

constexpr UINT kToastActionMsg = WM_APP + 2;
constexpr UINT kTrayMenuClipboardBaseId = 2000;

struct ToastActionDispatch {
  std::string action_id;
  int session = 0;
  int notif_id = 0;
};

static bool WriteWindowsClipboardImage(HWND hwnd, const std::string& utf8_path) {
  if (utf8_path.empty()) return false;
  int wlen = MultiByteToWideChar(CP_UTF8, 0, utf8_path.c_str(), -1, nullptr, 0);
  if (wlen <= 1) return false;
  std::wstring wpath(static_cast<size_t>(wlen - 1), L'\0');
  MultiByteToWideChar(CP_UTF8, 0, utf8_path.c_str(), -1, &wpath[0], wlen);

  HRESULT co_hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  bool should_uninit = SUCCEEDED(co_hr);

  IWICImagingFactory* factory = nullptr;
  IWICBitmapDecoder* decoder = nullptr;
  IWICBitmapFrameDecode* frame = nullptr;
  IWICFormatConverter* converter = nullptr;
  bool ok = false;

  HRESULT hr = CoCreateInstance(
      CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER,
      IID_PPV_ARGS(&factory));
  if (SUCCEEDED(hr) && factory) {
    hr = factory->CreateDecoderFromFilename(
        wpath.c_str(), nullptr, GENERIC_READ,
        WICDecodeMetadataCacheOnLoad, &decoder);
  }
  if (SUCCEEDED(hr) && decoder) {
    hr = decoder->GetFrame(0, &frame);
  }
  if (SUCCEEDED(hr) && frame) {
    hr = factory->CreateFormatConverter(&converter);
  }
  if (SUCCEEDED(hr) && converter) {
    hr = converter->Initialize(
        frame, GUID_WICPixelFormat32bppBGRA,
        WICBitmapDitherTypeNone, nullptr, 0.0, WICBitmapPaletteTypeCustom);
  }
  UINT width = 0, height = 0;
  if (SUCCEEDED(hr) && converter) {
    hr = converter->GetSize(&width, &height);
  }
  if (SUCCEEDED(hr) && width > 0 && height > 0 && width <= 16384 && height <= 16384) {
    const UINT stride = width * 4;
    const size_t pixel_bytes = static_cast<size_t>(stride) * static_cast<size_t>(height);
    std::vector<BYTE> top_down(pixel_bytes);
    hr = converter->CopyPixels(nullptr, stride, static_cast<UINT>(pixel_bytes), top_down.data());
    if (SUCCEEDED(hr)) {
      const size_t dib_size = sizeof(BITMAPINFOHEADER) + pixel_bytes;
      HGLOBAL h_dib = GlobalAlloc(GMEM_MOVEABLE, dib_size);
      if (h_dib) {
        BYTE* dst = static_cast<BYTE*>(GlobalLock(h_dib));
        if (dst) {
          BITMAPINFOHEADER bih = {};
          bih.biSize = sizeof(BITMAPINFOHEADER);
          bih.biWidth = static_cast<LONG>(width);
          bih.biHeight = static_cast<LONG>(height);
          bih.biPlanes = 1;
          bih.biBitCount = 32;
          bih.biCompression = BI_RGB;
          bih.biSizeImage = static_cast<DWORD>(pixel_bytes);
          memcpy(dst, &bih, sizeof(BITMAPINFOHEADER));
          BYTE* dst_pixels = dst + sizeof(BITMAPINFOHEADER);
          for (UINT y = 0; y < height; ++y) {
            memcpy(
                dst_pixels + static_cast<size_t>(y) * stride,
                top_down.data() + static_cast<size_t>(height - 1 - y) * stride,
                stride);
          }
          GlobalUnlock(h_dib);

          HGLOBAL h_png = nullptr;
          {
            std::ifstream ifs(wpath.c_str(), std::ios::binary | std::ios::ate);
            if (ifs) {
              auto sz = ifs.tellg();
              if (sz >= 8 && sz <= 64 * 1024 * 1024) {
                static constexpr unsigned char kPngSig[8] = {
                    0x89, 'P', 'N', 'G', '\r', '\n', 0x1A, '\n'};
                unsigned char hdr[8] = {0};
                ifs.seekg(0, std::ios::beg);
                ifs.read(reinterpret_cast<char*>(hdr), 8);
                if (ifs && memcmp(hdr, kPngSig, 8) == 0) {
                  h_png = GlobalAlloc(GMEM_MOVEABLE, static_cast<size_t>(sz));
                  if (h_png) {
                    void* png_ptr = GlobalLock(h_png);
                    if (png_ptr) {
                      ifs.seekg(0, std::ios::beg);
                      ifs.read(static_cast<char*>(png_ptr), sz);
                      GlobalUnlock(h_png);
                      if (!ifs) {
                        GlobalFree(h_png);
                        h_png = nullptr;
                      }
                    } else {
                      GlobalFree(h_png);
                      h_png = nullptr;
                    }
                  }
                }
              }
            }
          }

          // For non-PNG images (JPEG/WebP/BMP/GIF), encode to PNG in RAM via WIC
          // so modern Chromium/Electron/Windows apps receive lossless PNG + CF_DIB.
          if (!h_png && factory && converter) {
            IStream* mem_stream = nullptr;
            if (SUCCEEDED(CreateStreamOnHGlobal(nullptr, TRUE, &mem_stream)) && mem_stream) {
              IWICBitmapEncoder* encoder = nullptr;
              IWICBitmapFrameEncode* enc_frame = nullptr;
              HRESULT ehr = factory->CreateEncoder(GUID_ContainerFormatPng, nullptr, &encoder);
              if (SUCCEEDED(ehr) && encoder) {
                ehr = encoder->Initialize(mem_stream, WICBitmapEncoderNoCache);
              }
              if (SUCCEEDED(ehr) && encoder) {
                ehr = encoder->CreateNewFrame(&enc_frame, nullptr);
              }
              if (SUCCEEDED(ehr) && enc_frame) {
                ehr = enc_frame->Initialize(nullptr);
              }
              if (SUCCEEDED(ehr) && enc_frame) {
                ehr = enc_frame->SetSize(width, height);
              }
              if (SUCCEEDED(ehr) && enc_frame) {
                WICPixelFormatGUID fmt = GUID_WICPixelFormat32bppBGRA;
                ehr = enc_frame->SetPixelFormat(&fmt);
              }
              if (SUCCEEDED(ehr) && enc_frame) {
                ehr = enc_frame->WritePixels(
                    height, stride, static_cast<UINT>(pixel_bytes), top_down.data());
              }
              if (SUCCEEDED(ehr) && enc_frame) {
                ehr = enc_frame->Commit();
              }
              if (SUCCEEDED(ehr) && encoder) {
                ehr = encoder->Commit();
              }
              HGLOBAL stream_hmem = nullptr;
              if (SUCCEEDED(ehr) &&
                  SUCCEEDED(GetHGlobalFromStream(mem_stream, &stream_hmem)) &&
                  stream_hmem) {
                STATSTG stg{};
                if (SUCCEEDED(mem_stream->Stat(&stg, STATFLAG_NONAME)) &&
                    stg.cbSize.QuadPart > 0 &&
                    stg.cbSize.QuadPart <= 64ULL * 1024ULL * 1024ULL) {
                  SIZE_T png_sz = static_cast<SIZE_T>(stg.cbSize.QuadPart);
                  void* src_png = GlobalLock(stream_hmem);
                  if (src_png) {
                    h_png = GlobalAlloc(GMEM_MOVEABLE, png_sz);
                    if (h_png) {
                      void* dst_png = GlobalLock(h_png);
                      if (dst_png) {
                        memcpy(dst_png, src_png, png_sz);
                        GlobalUnlock(h_png);
                      } else {
                        GlobalFree(h_png);
                        h_png = nullptr;
                      }
                    }
                    GlobalUnlock(stream_hmem);
                  }
                }
              }
              if (enc_frame) enc_frame->Release();
              if (encoder) encoder->Release();
              mem_stream->Release();
            }
          }

          bool opened = false;
          for (int attempt = 0; attempt < 5; ++attempt) {
            if (OpenClipboard(hwnd)) {
              opened = true;
              break;
            }
            Sleep(15);
          }
          if (opened) {
            EmptyClipboard();
            if (SetClipboardData(CF_DIB, h_dib) != nullptr) {
              h_dib = nullptr;
              ok = true;
            }
            if (h_png) {
              UINT png_fmt = RegisterClipboardFormatW(L"PNG");
              if (png_fmt != 0 && SetClipboardData(png_fmt, h_png) != nullptr) {
                h_png = nullptr;
                ok = true;
              }
            }
            CloseClipboard();
          }
          if (h_dib) GlobalFree(h_dib);
          if (h_png) GlobalFree(h_png);
        } else {
          GlobalFree(h_dib);
        }
      }
    }
  }

  if (converter) converter->Release();
  if (frame) frame->Release();
  if (decoder) decoder->Release();
  if (factory) factory->Release();
  if (should_uninit) CoUninitialize();
  return ok;
}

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

  notifications_ = std::make_unique<peerbolt::windows::WindowsNotificationManager>();
  HWND main_hwnd = GetHandle();
  notifications_->Initialize([main_hwnd](const std::string& action_id, int session, int notif_id) {
    if (!main_hwnd || !IsWindow(main_hwnd)) return;
    auto* payload = new ToastActionDispatch{action_id, session, notif_id};
    if (!PostMessageW(main_hwnd, kToastActionMsg, 0, reinterpret_cast<LPARAM>(payload))) {
      delete payload;
    }
  });

  native_channel_ = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      flutter_controller_->engine()->messenger(),
      "in.premansh.peerbolt/native",
      &flutter::StandardMethodCodec::GetInstance());
  native_channel_->SetMethodCallHandler(
      [this](const flutter::MethodCall<flutter::EncodableValue>& call,
             std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
        const std::string& method = call.method_name();
        if (method == "checkAndFixFirewallRules") {
          bool ok = peerbolt::windows::CheckFirewallRulesExist();
          if (!ok) {
            wchar_t exe_buf[MAX_PATH] = {0};
            DWORD len = GetModuleFileNameW(nullptr, exe_buf, MAX_PATH);
            if (len > 0) {
              ok = peerbolt::windows::AddScopedFirewallRulesCom(std::wstring(exe_buf, len));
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
          std::string wrapped = peerbolt::windows::DpapiWrapHex(raw_hex);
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
          std::string raw = peerbolt::windows::DpapiUnwrapHex(wrapped_hex);
          if (raw.empty()) {
            result->Success();
          } else {
            result->Success(flutter::EncodableValue(raw));
          }
        } else if (method == "startForegroundTransferService") {
          peerbolt::windows::SetTransferPowerLock(true);
          result->Success(flutter::EncodableValue(true));
        } else if (method == "stopForegroundTransferService") {
          peerbolt::windows::SetTransferPowerLock(false);
          result->Success(flutter::EncodableValue(true));
        } else if (method == "configureSystemTray") {
          bool enabled = false;
          std::string status = "PeerBolt - Ready";
          bool has_peers = false;
          std::vector<std::pair<std::string, std::string>> peers;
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
            auto peers_it = args->find(flutter::EncodableValue("clipboardPeers"));
            if (peers_it != args->end()) {
              if (const auto* list = std::get_if<flutter::EncodableList>(&peers_it->second)) {
                has_peers = true;
                for (const auto& item : *list) {
                  if (const auto* mp = std::get_if<flutter::EncodableMap>(&item)) {
                    std::string pid;
                    std::string pname;
                    for (const char* k : {"peerId", "id", "peer_id"}) {
                      auto pit = mp->find(flutter::EncodableValue(k));
                      if (pit != mp->end()) {
                        if (const auto* s = std::get_if<std::string>(&pit->second); s && !s->empty()) { pid = *s; break; }
                      }
                    }
                    for (const char* k : {"name", "displayName"}) {
                      auto nit = mp->find(flutter::EncodableValue(k));
                      if (nit != mp->end()) {
                        if (const auto* s = std::get_if<std::string>(&nit->second); s && !s->empty()) { pname = *s; break; }
                      }
                    }
                    if (!pid.empty() && !pname.empty()) {
                      peers.emplace_back(pid, pname);
                    }
                  }
                }
              }
            }
          }
          ConfigureSystemTray(enabled, status, has_peers ? &peers : nullptr);
          result->Success(flutter::EncodableValue(tray_active_));
        } else if (method == "bringWindowToFront") {
          BringToFront();
          result->Success(flutter::EncodableValue(true));
        } else if (method == "isWindowFocused") {
          result->Success(flutter::EncodableValue(IsWindowFocusedNow()));
        } else if (method == "setLaunchAtLogin") {
          bool enabled = false;
          if (const auto* args = std::get_if<flutter::EncodableMap>(call.arguments())) {
            auto it = args->find(flutter::EncodableValue("enabled"));
            if (it != args->end()) {
              if (const auto* b = std::get_if<bool>(&it->second)) enabled = *b;
            }
          }
          bool ok = false;
          HKEY hkey = nullptr;
          if (RegCreateKeyExW(
                  HKEY_CURRENT_USER,
                  L"Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                  0, nullptr, 0, KEY_SET_VALUE, nullptr, &hkey, nullptr) == ERROR_SUCCESS) {
            if (enabled) {
              wchar_t exe_path[MAX_PATH] = {0};
              DWORD len = GetModuleFileNameW(nullptr, exe_path, MAX_PATH);
              if (len > 0 && len < MAX_PATH) {
                std::wstring quoted = std::wstring(L"\"") + exe_path + L"\"";
                ok = RegSetValueExW(
                         hkey, L"PeerBolt", 0, REG_SZ,
                         reinterpret_cast<const BYTE*>(quoted.c_str()),
                         static_cast<DWORD>((quoted.size() + 1) * sizeof(wchar_t))) ==
                     ERROR_SUCCESS;
              }
            } else {
              LSTATUS st = RegDeleteValueW(hkey, L"PeerBolt");
              ok = (st == ERROR_SUCCESS || st == ERROR_FILE_NOT_FOUND);
            }
            RegCloseKey(hkey);
          }
          result->Success(flutter::EncodableValue(ok));
        } else if (method == "isLaunchAtLoginEnabled") {
          bool enabled = false;
          HKEY hkey = nullptr;
          if (RegOpenKeyExW(
                  HKEY_CURRENT_USER,
                  L"Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                  0, KEY_QUERY_VALUE, &hkey) == ERROR_SUCCESS) {
            DWORD type = 0;
            DWORD size = 0;
            enabled = (RegQueryValueExW(hkey, L"PeerBolt", nullptr, &type, nullptr, &size) ==
                           ERROR_SUCCESS &&
                       type == REG_SZ && size > sizeof(wchar_t));
            RegCloseKey(hkey);
          }
          result->Success(flutter::EncodableValue(enabled));
        } else if (method == "showNotification") {
          std::string title = "PeerBolt";
          std::string body;
          bool urgent = false;
          int notif_id = ++next_notif_id_;
          int session = 0;
          std::string copy_text;
          std::vector<peerbolt::windows::ToastAction> actions;
          if (const auto* args = std::get_if<flutter::EncodableMap>(call.arguments())) {
            auto get_str = [&](const char* key) -> std::string {
              auto it = args->find(flutter::EncodableValue(key));
              if (it != args->end()) {
                if (const auto* s = std::get_if<std::string>(&it->second)) return *s;
              }
              return std::string();
            };
            auto get_int = [&](const char* key, int fallback) -> int {
              auto it = args->find(flutter::EncodableValue(key));
              if (it != args->end()) {
                if (const auto* v32 = std::get_if<int32_t>(&it->second)) return *v32;
                if (const auto* v64 = std::get_if<int64_t>(&it->second)) return static_cast<int>(*v64);
              }
              return fallback;
            };
            std::string t = get_str("title");
            if (!t.empty()) title = t;
            body = get_str("body");
            copy_text = get_str("copyText");
            notif_id = get_int("id", notif_id);
            session = get_int("session", 0);
            auto urg_it = args->find(flutter::EncodableValue("urgent"));
            if (urg_it != args->end()) {
              if (const auto* b = std::get_if<bool>(&urg_it->second)) urgent = *b;
            }
            auto act_it = args->find(flutter::EncodableValue("actions"));
            if (act_it != args->end()) {
              if (const auto* list = std::get_if<flutter::EncodableList>(&act_it->second)) {
                for (const auto& elem : *list) {
                  if (const auto* mp = std::get_if<flutter::EncodableMap>(&elem)) {
                    std::string aid;
                    std::string lbl;
                    auto id_it = mp->find(flutter::EncodableValue("id"));
                    if (id_it == mp->end()) id_it = mp->find(flutter::EncodableValue("actionId"));
                    if (id_it != mp->end()) {
                      if (const auto* s = std::get_if<std::string>(&id_it->second)) aid = *s;
                    }
                    auto lb_it = mp->find(flutter::EncodableValue("label"));
                    if (lb_it == mp->end()) lb_it = mp->find(flutter::EncodableValue("title"));
                    if (lb_it != mp->end()) {
                      if (const auto* s = std::get_if<std::string>(&lb_it->second)) lbl = *s;
                    }
                    if (!aid.empty() && !lbl.empty()) {
                      actions.push_back({aid, lbl});
                    }
                  }
                }
              }
            }
          }
          if (!copy_text.empty()) {
            notif_copy_text_[notif_id] = copy_text;
          } else {
            notif_copy_text_.erase(notif_id);
          }
          bool shown = notifications_ &&
                       notifications_->ShowToast(notif_id, session, title, body, urgent, actions);
          if (!shown) {
            if (tray_active_) {
              ShowTrayBalloonFallback(title, body);
              shown = true;
            } else if (!IsWindowFocusedNow()) {
              FLASHWINFO fwi{};
              fwi.cbSize = sizeof(FLASHWINFO);
              fwi.hwnd = GetHandle();
              fwi.dwFlags = FLASHW_TRAY | FLASHW_TIMERNOFG;
              fwi.uCount = 3;
              FlashWindowEx(&fwi);
            }
          }
          result->Success(flutter::EncodableValue(shown));
        } else if (method == "dismissNotification") {
          int notif_id = 0;
          if (const auto* args = std::get_if<flutter::EncodableMap>(call.arguments())) {
            auto it = args->find(flutter::EncodableValue("id"));
            if (it != args->end()) {
              if (const auto* v32 = std::get_if<int32_t>(&it->second)) notif_id = *v32;
              if (const auto* v64 = std::get_if<int64_t>(&it->second)) notif_id = static_cast<int>(*v64);
            }
          }
          if (notif_id != 0) {
            notif_copy_text_.erase(notif_id);
            if (notifications_) notifications_->DismissToast(notif_id);
          }
          result->Success(flutter::EncodableValue(true));
        } else if (method == "readRichClipboard") {
          result->Success(flutter::EncodableValue(ReadWindowsRichClipboard(GetHandle())));
        } else if (method == "writeClipboardImage") {
          std::string path;
          if (const auto* args = std::get_if<flutter::EncodableMap>(call.arguments())) {
            auto it = args->find(flutter::EncodableValue("path"));
            if (it != args->end()) {
              if (const auto* s = std::get_if<std::string>(&it->second)) path = *s;
            }
          }
          bool ok = WriteWindowsClipboardImage(GetHandle(), path);
          result->Success(flutter::EncodableValue(ok));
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

void FlutterWindow::ConfigureSystemTray(
    bool enabled,
    const std::string& status_label,
    const std::vector<std::pair<std::string, std::string>>* clipboard_peers) {
  minimize_to_tray_ = enabled;
  if (!status_label.empty()) {
    tray_status_label_ = Utf8ToWide(status_label);
  }
  if (clipboard_peers != nullptr) {
    tray_clipboard_peers_ = *clipboard_peers;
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

bool FlutterWindow::IsWindowFocusedNow() {
  HWND hwnd = GetHandle();
  if (!hwnd) return false;
  if (!IsWindowVisible(hwnd) || IsIconic(hwnd)) return false;
  return GetForegroundWindow() == hwnd;
}

void FlutterWindow::ShowTrayBalloonFallback(const std::string& title,
                                            const std::string& body) {
  if (!tray_active_) return;
  HWND hwnd = GetHandle();
  if (!hwnd) return;
  NOTIFYICONDATAW nid{};
  nid.cbSize = sizeof(NOTIFYICONDATAW);
  nid.hWnd = hwnd;
  nid.uID = kTrayIconId;
  nid.uFlags = NIF_INFO;
  nid.dwInfoFlags = NIIF_INFO;
  std::wstring wt = Utf8ToWide(title);
  std::wstring wb = Utf8ToWide(body);
  wcsncpy_s(nid.szInfoTitle, _countof(nid.szInfoTitle), wt.c_str(), _TRUNCATE);
  wcsncpy_s(nid.szInfo, _countof(nid.szInfo), wb.c_str(), _TRUNCATE);
  Shell_NotifyIconW(NIM_MODIFY, &nid);
}

namespace {

struct TrayCodePromptState {
  HWND edit = nullptr;
  std::wstring result;
  bool accepted = false;
  bool done = false;
};

std::string TrayWideToUtf8(const std::wstring& w) {
  if (w.empty()) return {};
  int needed = WideCharToMultiByte(CP_UTF8, 0, w.data(), static_cast<int>(w.size()),
                                   nullptr, 0, nullptr, nullptr);
  if (needed <= 0) return {};
  std::string out(static_cast<size_t>(needed), '\0');
  WideCharToMultiByte(CP_UTF8, 0, w.data(), static_cast<int>(w.size()),
                      out.data(), needed, nullptr, nullptr);
  return out;
}

LRESULT CALLBACK TrayCodePromptProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
  auto* st = reinterpret_cast<TrayCodePromptState*>(
      GetWindowLongPtrW(hwnd, GWLP_USERDATA));
  switch (msg) {
    case WM_CREATE: {
      auto* cs = reinterpret_cast<CREATESTRUCTW*>(lp);
      SetWindowLongPtrW(hwnd, GWLP_USERDATA,
                        reinterpret_cast<LONG_PTR>(cs->lpCreateParams));
      return 0;
    }
    case WM_COMMAND: {
      const WORD id = LOWORD(wp);
      if (st && id == IDOK) {
        int len = GetWindowTextLengthW(st->edit);
        if (len > 0) {
          std::wstring buf(static_cast<size_t>(len + 1), L'\0');
          GetWindowTextW(st->edit, buf.data(), len + 1);
          buf.resize(static_cast<size_t>(len));
          st->result = buf;
        }
        st->accepted = true;
        st->done = true;
        DestroyWindow(hwnd);
        return 0;
      }
      if (st && id == IDCANCEL) {
        st->accepted = false;
        st->done = true;
        DestroyWindow(hwnd);
        return 0;
      }
      break;
    }
    case WM_CLOSE:
      if (st) {
        st->accepted = false;
        st->done = true;
      }
      DestroyWindow(hwnd);
      return 0;
  }
  return DefWindowProcW(hwnd, msg, wp, lp);
}

bool PromptTrayClipboardCodeWin32(std::string* out_utf8) {
  static std::wstring last_code;
  static bool registered = false;
  constexpr wchar_t kClassName[] = L"PeerBoltTrayCodePrompt";
  HINSTANCE hinst = GetModuleHandleW(nullptr);
  if (!registered) {
    WNDCLASSW wc{};
    wc.lpfnWndProc = TrayCodePromptProc;
    wc.hInstance = hinst;
    wc.hCursor = LoadCursor(nullptr, IDC_ARROW);
    wc.hbrBackground = reinterpret_cast<HBRUSH>(COLOR_WINDOW + 1);
    wc.lpszClassName = kClassName;
    if (RegisterClassW(&wc) || GetLastError() == ERROR_CLASS_ALREADY_EXISTS) {
      registered = true;
    }
  }

  constexpr int kW = 380;
  constexpr int kH = 152;
  int x = (GetSystemMetrics(SM_CXSCREEN) - kW) / 2;
  int y = (GetSystemMetrics(SM_CYSCREEN) - kH) / 2;

  TrayCodePromptState st;
  HWND dlg = CreateWindowExW(
      WS_EX_TOPMOST | WS_EX_DLGMODALFRAME,
      kClassName,
      L"Send Clipboard by Code or IP",
      WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
      x, y, kW, kH,
      nullptr, nullptr, hinst, &st);
  if (!dlg) return false;

  HFONT font = static_cast<HFONT>(GetStockObject(DEFAULT_GUI_FONT));
  HWND lbl = CreateWindowExW(
      0, L"STATIC", L"Enter 6-digit PIN, PB- code, or IP:port:",
      WS_CHILD | WS_VISIBLE,
      14, 14, kW - 36, 20, dlg, nullptr, hinst, nullptr);
  st.edit = CreateWindowExW(
      WS_EX_CLIENTEDGE, L"EDIT", last_code.c_str(),
      WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
      14, 38, kW - 36, 24, dlg, reinterpret_cast<HMENU>(1001), hinst, nullptr);
  HWND btn_ok = CreateWindowExW(
      0, L"BUTTON", L"Send",
      WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON,
      kW - 186, 76, 76, 26, dlg, reinterpret_cast<HMENU>(IDOK), hinst, nullptr);
  HWND btn_cancel = CreateWindowExW(
      0, L"BUTTON", L"Cancel",
      WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
      kW - 100, 76, 76, 26, dlg, reinterpret_cast<HMENU>(IDCANCEL), hinst, nullptr);

  SendMessageW(lbl, WM_SETFONT, reinterpret_cast<WPARAM>(font), TRUE);
  SendMessageW(st.edit, WM_SETFONT, reinterpret_cast<WPARAM>(font), TRUE);
  SendMessageW(btn_ok, WM_SETFONT, reinterpret_cast<WPARAM>(font), TRUE);
  SendMessageW(btn_cancel, WM_SETFONT, reinterpret_cast<WPARAM>(font), TRUE);

  SetForegroundWindow(dlg);
  SetFocus(st.edit);
  SendMessageW(st.edit, EM_SETSEL, 0, -1);

  MSG msg;
  while (!st.done && GetMessageW(&msg, nullptr, 0, 0) > 0) {
    if (!IsDialogMessageW(dlg, &msg)) {
      TranslateMessage(&msg);
      DispatchMessageW(&msg);
    }
  }

  if (!st.accepted) return false;
  auto trimmed = st.result;
  while (!trimmed.empty() && iswspace(trimmed.front())) trimmed.erase(trimmed.begin());
  while (!trimmed.empty() && iswspace(trimmed.back())) trimmed.pop_back();
  if (trimmed.empty()) return false;
  last_code = trimmed;
  *out_utf8 = TrayWideToUtf8(trimmed);
  return !out_utf8->empty();
}

}  // namespace

void FlutterWindow::ShowTrayContextMenu(HWND hwnd) {
  HMENU menu = CreatePopupMenu();
  if (!menu) return;
  AppendMenuW(menu, MF_STRING | MF_GRAYED, kTrayMenuStatusId,
              tray_status_label_.c_str());
  AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);

  HMENU clip_menu = CreatePopupMenu();
  if (clip_menu) {
    constexpr UINT kTrayMenuClipboardCodeId = 41999;
    if (tray_clipboard_peers_.empty()) {
      AppendMenuW(clip_menu, MF_STRING | MF_GRAYED, 0,
                  L"No online trusted peers");
    } else {
      for (size_t i = 0; i < tray_clipboard_peers_.size(); ++i) {
        std::wstring label = Utf8ToWide(tray_clipboard_peers_[i].second);
        AppendMenuW(clip_menu, MF_STRING,
                    kTrayMenuClipboardBaseId + static_cast<UINT>(i),
                    label.c_str());
      }
    }
    AppendMenuW(clip_menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(clip_menu, MF_STRING, kTrayMenuClipboardCodeId,
                L"Enter Code / IP\u2026");
    AppendMenuW(menu, MF_POPUP, reinterpret_cast<UINT_PTR>(clip_menu),
                L"Send Clipboard");
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
  }

  AppendMenuW(menu, MF_STRING, kTrayMenuOpenId, L"Open PeerBolt");
  AppendMenuW(menu, MF_STRING, kTrayMenuQuitId, L"Quit PeerBolt");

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
  } else if (cmd == 41999) {
    std::string code_utf8;
    if (PromptTrayClipboardCodeWin32(&code_utf8) && native_channel_) {
      flutter::EncodableMap args;
      args[flutter::EncodableValue("peerId")] =
          flutter::EncodableValue("code:" + code_utf8);
      native_channel_->InvokeMethod(
          "onTraySendClipboard",
          std::make_unique<flutter::EncodableValue>(args));
    }
  } else if (cmd >= kTrayMenuClipboardBaseId &&
             cmd < kTrayMenuClipboardBaseId + tray_clipboard_peers_.size()) {
    size_t idx = static_cast<size_t>(cmd - kTrayMenuClipboardBaseId);
    if (native_channel_) {
      flutter::EncodableMap args;
      args[flutter::EncodableValue("peerId")] =
          flutter::EncodableValue(tray_clipboard_peers_[idx].first);
      native_channel_->InvokeMethod(
          "onTraySendClipboard",
          std::make_unique<flutter::EncodableValue>(args));
    }
  }
}

void FlutterWindow::OnDestroy() {
  if (notifications_) { notifications_->Shutdown(); notifications_.reset(); }
  RemoveSystemTray();
  DragAcceptFiles(GetHandle(), FALSE);
  peerbolt::windows::SetTransferPowerLock(false);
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
  // Intercept WM_CLOSE before Flutter's lifecycle manager can invoke didRequestAppExit() and dispose the Rust engine.
  if (message == WM_CLOSE && !force_quit_ && minimize_to_tray_ && tray_active_) {
    ShowWindow(hwnd, SW_HIDE);
    return 0;
  }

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
        ShowWindow(hwnd, SW_HIDE);
        return 0;
      }
      break;
    case kTrayCallbackMsg:
      if (lparam == WM_LBUTTONUP || lparam == WM_LBUTTONDBLCLK ||
          lparam == NIN_BALLOONUSERCLICK) {
        BringToFront();
      } else if (lparam == WM_RBUTTONUP || lparam == WM_CONTEXTMENU) {
        ShowTrayContextMenu(hwnd);
      }
      return 0;
    case kToastActionMsg: {
      std::unique_ptr<ToastActionDispatch> payload(
          reinterpret_cast<ToastActionDispatch*>(lparam));
      if (!payload) return 0;
      if (payload->action_id == "open") {
        BringToFront();
      } else {
        if (payload->action_id == "review" ||
            payload->action_id == "open_trusted" ||
            payload->action_id == "open_partials" ||
            payload->action_id == "open_history") {
          BringToFront();
        }
        std::string copy_text;
        auto it = notif_copy_text_.find(payload->notif_id);
        if (it != notif_copy_text_.end()) {
          copy_text = it->second;
          if (payload->action_id == "copy") {
            peerbolt::windows::WindowsNotificationManager::CopyUtf8ToClipboard(
                hwnd, copy_text);
          }
          notif_copy_text_.erase(it);
        }
        if (native_channel_) {
          flutter::EncodableMap args;
          args[flutter::EncodableValue("actionId")] =
              flutter::EncodableValue(payload->action_id);
          args[flutter::EncodableValue("session")] =
              flutter::EncodableValue(payload->session);
          args[flutter::EncodableValue("id")] =
              flutter::EncodableValue(payload->notif_id);
          if (!copy_text.empty()) {
            args[flutter::EncodableValue("copyText")] =
                flutter::EncodableValue(copy_text);
          }
          native_channel_->InvokeMethod(
              "onNotificationAction",
              std::make_unique<flutter::EncodableValue>(args));
        }
      }
      return 0;
    }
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
          std::wstring buf(len + 1, L'\0');
          UINT written = DragQueryFileW(hdrop, i, buf.data(), len + 1);
          if (written > 0) {
            buf.resize(written);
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
