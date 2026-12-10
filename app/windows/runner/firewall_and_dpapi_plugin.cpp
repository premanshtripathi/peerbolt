//
//  firewall_and_dpapi_plugin.cpp
//  Straight Send Windows Native Platform Helper (§5.1, §8.3 & Appendix C.4).
//

#include "firewall_and_dpapi_plugin.h"

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <wincrypt.h>
#include <netfw.h>
#include <shellapi.h>
#include <sstream>
#include <iomanip>
#include <cstring>

#pragma comment(lib, "crypt32.lib")
#pragma comment(lib, "ole32.lib")
#pragma comment(lib, "oleaut32.lib")
#pragma comment(lib, "shell32.lib")

namespace secureshare {
namespace windows {

namespace {

std::vector<uint8_t> HexToBytes(const std::string& hex) {
    std::vector<uint8_t> bytes;
    if (hex.length() % 2 != 0) return bytes;
    bytes.reserve(hex.length() / 2);
    for (size_t i = 0; i < hex.length(); i += 2) {
        std::string byteString = hex.substr(i, 2);
        char* end = nullptr;
        uint8_t byte = static_cast<uint8_t>(strtol(byteString.c_str(), &end, 16));
        if (end != byteString.c_str() + 2) return {};
        bytes.push_back(byte);
    }
    return bytes;
}

std::string BytesToHex(const uint8_t* data, size_t len) {
    std::ostringstream oss;
    oss << std::hex << std::setfill('0');
    for (size_t i = 0; i < len; ++i) {
        oss << std::setw(2) << static_cast<int>(data[i]);
    }
    return oss.str();
}

} // namespace

// MARK: - DPAPI Key Wrapping (§5.1)

bool DpapiWrap(const uint8_t* raw_key, size_t len, std::vector<uint8_t>& out_blob) {
    if (!raw_key || len == 0) return false;

    DATA_BLOB data_in;
    data_in.pbData = const_cast<BYTE*>(reinterpret_cast<const BYTE*>(raw_key));
    data_in.cbData = static_cast<DWORD>(len);

    DATA_BLOB data_out = { 0, nullptr };

    // CRYPTPROTECT_UI_FORBIDDEN ensures zero modal UI prompts
    BOOL res = CryptProtectData(
        &data_in,
        L"Straight Send Identity Master Key",
        nullptr, // Optional entropy
        nullptr, // Reserved
        nullptr, // Prompt struct
        CRYPTPROTECT_UI_FORBIDDEN,
        &data_out
    );

    if (!res || !data_out.pbData) {
        return false;
    }

    out_blob.assign(data_out.pbData, data_out.pbData + data_out.cbData);
    LocalFree(data_out.pbData);
    return true;
}

bool DpapiUnwrap(const uint8_t* blob, size_t len, std::vector<uint8_t>& out_key) {
    if (!blob || len == 0) return false;

    DATA_BLOB data_in;
    data_in.pbData = const_cast<BYTE*>(reinterpret_cast<const BYTE*>(blob));
    data_in.cbData = static_cast<DWORD>(len);

    DATA_BLOB data_out = { 0, nullptr };

    BOOL res = CryptUnprotectData(
        &data_in,
        nullptr, // Description out
        nullptr, // Optional entropy
        nullptr, // Reserved
        nullptr, // Prompt struct
        CRYPTPROTECT_UI_FORBIDDEN,
        &data_out
    );

    if (!res || !data_out.pbData) {
        return false;
    }

    out_key.assign(data_out.pbData, data_out.pbData + data_out.cbData);
    SecureZeroMemory(data_out.pbData, data_out.cbData);
    LocalFree(data_out.pbData);
    return true;
}

std::string DpapiWrapHex(const std::string& raw_key_hex) {
    auto raw_bytes = HexToBytes(raw_key_hex);
    if (raw_bytes.size() != 32) return "";

    std::vector<uint8_t> wrapped_blob;
    if (!DpapiWrap(raw_bytes.data(), raw_bytes.size(), wrapped_blob)) {
        return "";
    }
    return BytesToHex(wrapped_blob.data(), wrapped_blob.size());
}

std::string DpapiUnwrapHex(const std::string& wrapped_hex) {
    auto wrapped_bytes = HexToBytes(wrapped_hex);
    if (wrapped_bytes.empty()) return "";

    std::vector<uint8_t> raw_key;
    if (!DpapiUnwrap(wrapped_bytes.data(), wrapped_bytes.size(), raw_key)) {
        return "";
    }
    if (raw_key.size() != 32) {
        SecureZeroMemory(raw_key.data(), raw_key.size());
        return "";
    }
    std::string hex = BytesToHex(raw_key.data(), raw_key.size());
    SecureZeroMemory(raw_key.data(), raw_key.size());
    return hex;
}

// MARK: - Power Lock Helper (§8.3)

void SetTransferPowerLock(bool enable) {
    if (enable) {
        // Keep system awake during active multi-gigabyte transfers
        SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
    } else {
        SetThreadExecutionState(ES_CONTINUOUS);
    }
}

// MARK: - Windows Firewall Verification & Elevated Setup (§8.3 & Appendix C.4)

bool CheckFirewallRulesExist() {
    HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    bool co_initialized = SUCCEEDED(hr);

    INetFwPolicy2* fw_policy = nullptr;
    hr = CoCreateInstance(
        __uuidof(NetFwPolicy2),
        nullptr,
        CLSCTX_INPROC_SERVER,
        __uuidof(INetFwPolicy2),
        reinterpret_cast<void**>(&fw_policy)
    );

    if (FAILED(hr) || !fw_policy) {
        if (co_initialized) CoUninitialize();
        return false;
    }

    INetFwRules* rules = nullptr;
    hr = fw_policy->get_Rules(&rules);
    if (FAILED(hr) || !rules) {
        fw_policy->Release();
        if (co_initialized) CoUninitialize();
        return false;
    }

    // Probe if rule "Straight Send TCP" exists
    INetFwRule* rule = nullptr;
    BSTR rule_name = SysAllocString(L"Straight Send TCP");
    hr = rules->Item(rule_name, &rule);
    SysFreeString(rule_name);

    bool rule_exists = SUCCEEDED(hr) && rule != nullptr;
    if (rule) rule->Release();
    rules->Release();
    fw_policy->Release();
    if (co_initialized) CoUninitialize();

    return rule_exists;
}

bool AddScopedFirewallRulesCom(const std::wstring& exe_path) {
    HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    bool co_initialized = SUCCEEDED(hr);

    INetFwPolicy2* fw_policy = nullptr;
    hr = CoCreateInstance(
        __uuidof(NetFwPolicy2),
        nullptr,
        CLSCTX_INPROC_SERVER,
        __uuidof(INetFwPolicy2),
        reinterpret_cast<void**>(&fw_policy)
    );

    if (FAILED(hr) || !fw_policy) {
        if (co_initialized) CoUninitialize();
        return false;
    }

    INetFwRules* rules = nullptr;
    hr = fw_policy->get_Rules(&rules);
    if (FAILED(hr) || !rules) {
        fw_policy->Release();
        if (co_initialized) CoUninitialize();
        return false;
    }

    // 1. Add TCP rule: 53330, LocalSubnet,169.254.0.0/16,fe80::/10
    INetFwRule* tcp_rule = nullptr;
    hr = CoCreateInstance(__uuidof(NetFwRule), nullptr, CLSCTX_INPROC_SERVER, __uuidof(INetFwRule), reinterpret_cast<void**>(&tcp_rule));
    if (SUCCEEDED(hr) && tcp_rule) {
        BSTR name = SysAllocString(L"Straight Send TCP");
        BSTR desc = SysAllocString(L"Straight Send direct device-to-device transfer");
        BSTR prog = SysAllocString(exe_path.c_str());
        BSTR ports = SysAllocString(L"53330");
        BSTR remote_ips = SysAllocString(L"LocalSubnet,169.254.0.0/16,fe80::/10");

        tcp_rule->put_Name(name);
        tcp_rule->put_Description(desc);
        tcp_rule->put_ApplicationName(prog);
        tcp_rule->put_Protocol(NET_FW_IP_PROTOCOL_TCP);
        tcp_rule->put_LocalPorts(ports);
        tcp_rule->put_RemoteAddresses(remote_ips);
        tcp_rule->put_Direction(NET_FW_RULE_DIR_IN);
        tcp_rule->put_Action(NET_FW_ACTION_ALLOW);
        tcp_rule->put_Profiles(NET_FW_PROFILE2_ALL);
        tcp_rule->put_Enabled(VARIANT_TRUE);

        rules->Add(tcp_rule);

        SysFreeString(name);
        SysFreeString(desc);
        SysFreeString(prog);
        SysFreeString(ports);
        SysFreeString(remote_ips);
        tcp_rule->Release();
    }

    // 2. Add UDP rule: 5353, 53318, LocalSubnet,169.254.0.0/16,fe80::/10
    INetFwRule* udp_rule = nullptr;
    hr = CoCreateInstance(__uuidof(NetFwRule), nullptr, CLSCTX_INPROC_SERVER, __uuidof(INetFwRule), reinterpret_cast<void**>(&udp_rule));
    if (SUCCEEDED(hr) && udp_rule) {
        BSTR name = SysAllocString(L"Straight Send UDP");
        BSTR desc = SysAllocString(L"Straight Send discovery beacons and mDNS");
        BSTR prog = SysAllocString(exe_path.c_str());
        BSTR ports = SysAllocString(L"5353,53318");
        BSTR remote_ips = SysAllocString(L"LocalSubnet,169.254.0.0/16,fe80::/10");

        udp_rule->put_Name(name);
        udp_rule->put_Description(desc);
        udp_rule->put_ApplicationName(prog);
        udp_rule->put_Protocol(NET_FW_IP_PROTOCOL_UDP);
        udp_rule->put_LocalPorts(ports);
        udp_rule->put_RemoteAddresses(remote_ips);
        udp_rule->put_Direction(NET_FW_RULE_DIR_IN);
        udp_rule->put_Action(NET_FW_ACTION_ALLOW);
        udp_rule->put_Profiles(NET_FW_PROFILE2_ALL);
        udp_rule->put_Enabled(VARIANT_TRUE);

        rules->Add(udp_rule);

        SysFreeString(name);
        SysFreeString(desc);
        SysFreeString(prog);
        SysFreeString(ports);
        SysFreeString(remote_ips);
        udp_rule->Release();
    }

    rules->Release();
    fw_policy->Release();
    if (co_initialized) CoUninitialize();

    return true;
}

bool LaunchElevatedFirewallSetup(const std::wstring& bat_path) {
    SHELLEXECUTEINFOW sei = { sizeof(sei) };
    sei.lpVerb = L"runas"; // UAC elevation prompt
    sei.lpFile = bat_path.c_str();
    sei.nShow = SW_HIDE;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS;

    if (!ShellExecuteExW(&sei)) {
        return false;
    }

    if (sei.hProcess) {
        WaitForSingleObject(sei.hProcess, 15000); // 15-second timeout
        DWORD exit_code = 0;
        GetExitCodeProcess(sei.hProcess, &exit_code);
        CloseHandle(sei.hProcess);
        return exit_code == 0;
    }
    return true;
}

} // namespace windows
} // namespace secureshare

// MARK: - C-ABI Exports for FFI Integration

extern "C" {

char* win_dpapi_wrap(const char* raw_hex) {
    if (!raw_hex) return nullptr;
    std::string res = secureshare::windows::DpapiWrapHex(raw_hex);
    if (res.empty()) return nullptr;
    char* out = static_cast<char*>(malloc(res.length() + 1));
    if (out) {
        memcpy(out, res.c_str(), res.length() + 1);
    }
    return out;
}

char* win_dpapi_unwrap(const char* wrapped_hex) {
    if (!wrapped_hex) return nullptr;
    std::string res = secureshare::windows::DpapiUnwrapHex(wrapped_hex);
    if (res.empty()) return nullptr;
    char* out = static_cast<char*>(malloc(res.length() + 1));
    if (out) {
        memcpy(out, res.c_str(), res.length() + 1);
    }
    return out;
}

void win_free_string(char* str) {
    if (str) {
        free(str);
    }
}

int win_set_power_lock(int enable) {
    secureshare::windows::SetTransferPowerLock(enable != 0);
    return 0;
}

int win_check_firewall_rules() {
    return secureshare::windows::CheckFirewallRulesExist() ? 1 : 0;
}

int win_fix_firewall_rules(const wchar_t* bat_path) {
    if (!bat_path) return -1;
    return secureshare::windows::LaunchElevatedFirewallSetup(bat_path) ? 0 : -1;
}

}

