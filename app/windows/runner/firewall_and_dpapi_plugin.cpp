// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//
//  firewall_and_dpapi_plugin.cpp
//  PeerBolt Windows Native Platform Helper (§5.1, §8.3 & Appendix C.4).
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
#include <cwchar>

#pragma comment(lib, "crypt32.lib")
#pragma comment(lib, "ole32.lib")
#pragma comment(lib, "oleaut32.lib")
#pragma comment(lib, "shell32.lib")

namespace peerbolt {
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
        L"PeerBolt Identity Master Key",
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

namespace {

bool HasValidInboundAllowRule(
    INetFwRules* rules,
    const wchar_t* rule_name,
    LONG expected_protocol,
    const wchar_t* required_port_substr) {
    if (!rules || !rule_name || !required_port_substr) return false;
    BSTR bname = SysAllocString(rule_name);
    if (!bname) return false;

    INetFwRule* rule = nullptr;
    HRESULT hr = rules->Item(bname, &rule);
    SysFreeString(bname);
    if (FAILED(hr) || !rule) return false;

    bool valid = false;
    VARIANT_BOOL enabled = VARIANT_FALSE;
    NET_FW_ACTION action = NET_FW_ACTION_BLOCK;
    NET_FW_RULE_DIRECTION dir = NET_FW_RULE_DIR_OUT;
    LONG proto = 0;
    long profiles = 0;
    BSTR local_ports = nullptr;
    BSTR app_name = nullptr;

    if (SUCCEEDED(rule->get_Enabled(&enabled)) && enabled == VARIANT_TRUE &&
        SUCCEEDED(rule->get_Action(&action)) && action == NET_FW_ACTION_ALLOW &&
        SUCCEEDED(rule->get_Direction(&dir)) && dir == NET_FW_RULE_DIR_IN &&
        SUCCEEDED(rule->get_Protocol(&proto)) && proto == expected_protocol &&
        SUCCEEDED(rule->get_Profiles(&profiles)) &&
        ((profiles & (NET_FW_PROFILE2_PRIVATE | NET_FW_PROFILE2_PUBLIC)) ==
         (NET_FW_PROFILE2_PRIVATE | NET_FW_PROFILE2_PUBLIC)) &&
        SUCCEEDED(rule->get_LocalPorts(&local_ports)) && local_ports != nullptr) {
        bool app_matches = true;
        if (SUCCEEDED(rule->get_ApplicationName(&app_name)) &&
            app_name != nullptr && app_name[0] != L'\0') {
            wchar_t current_exe[MAX_PATH] = {};
            DWORD exe_len = GetModuleFileNameW(nullptr, current_exe, MAX_PATH);
            if (exe_len > 0 && exe_len < MAX_PATH) {
                app_matches = (_wcsicmp(app_name, current_exe) == 0);
            }
        }
        valid = app_matches &&
                ((wcsstr(local_ports, required_port_substr) != nullptr) ||
                 (wcscmp(local_ports, L"*") == 0));
    }

    if (app_name) SysFreeString(app_name);
    if (local_ports) SysFreeString(local_ports);
    rule->Release();
    return valid;
}

void RemoveFirewallRulesByName(INetFwRules* rules, const wchar_t* rule_name) {
    if (!rules || !rule_name) return;
    BSTR bname = SysAllocString(rule_name);
    if (!bname) return;

    for (int attempt = 0; attempt < 8; ++attempt) {
        INetFwRule* existing = nullptr;
        if (FAILED(rules->Item(bname, &existing)) || !existing) break;
        existing->Release();
        if (FAILED(rules->Remove(bname))) break;
    }
    SysFreeString(bname);
}

bool AddSingleFirewallRule(
    INetFwRules* rules,
    const wchar_t* rule_name,
    const wchar_t* desc,
    const std::wstring& exe_path,
    LONG protocol,
    const wchar_t* ports,
    const wchar_t* remote_ips) {
    if (!rules) return false;
    RemoveFirewallRulesByName(rules, rule_name);

    INetFwRule* fw_rule = nullptr;
    HRESULT hr = CoCreateInstance(
        __uuidof(NetFwRule),
        nullptr,
        CLSCTX_INPROC_SERVER,
        __uuidof(INetFwRule),
        reinterpret_cast<void**>(&fw_rule));
    if (FAILED(hr) || !fw_rule) return false;

    BSTR bname = SysAllocString(rule_name);
    BSTR bdesc = SysAllocString(desc);
    BSTR bprog = SysAllocString(exe_path.c_str());
    BSTR bports = SysAllocString(ports);
    BSTR bremote = SysAllocString(remote_ips);

    bool added = false;
    if (bname && bdesc && bprog && bports && bremote) {
        fw_rule->put_Name(bname);
        fw_rule->put_Description(bdesc);
        if (!exe_path.empty()) {
            fw_rule->put_ApplicationName(bprog);
        }
        fw_rule->put_Protocol(protocol);
        fw_rule->put_LocalPorts(bports);
        fw_rule->put_RemoteAddresses(bremote);
        fw_rule->put_Direction(NET_FW_RULE_DIR_IN);
        fw_rule->put_Action(NET_FW_ACTION_ALLOW);
        fw_rule->put_Profiles(NET_FW_PROFILE2_ALL);
        fw_rule->put_Enabled(VARIANT_TRUE);

        added = SUCCEEDED(rules->Add(fw_rule));
    }

    if (bname) SysFreeString(bname);
    if (bdesc) SysFreeString(bdesc);
    if (bprog) SysFreeString(bprog);
    if (bports) SysFreeString(bports);
    if (bremote) SysFreeString(bremote);
    fw_rule->Release();
    return added;
}

} // namespace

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

    const bool has_helper_rules =
        HasValidInboundAllowRule(rules, L"PeerBolt TCP (41330-41349)", NET_FW_IP_PROTOCOL_TCP, L"41330") &&
        HasValidInboundAllowRule(rules, L"PeerBolt UDP Discovery (41318)", NET_FW_IP_PROTOCOL_UDP, L"41318");
    const bool has_com_or_bat_rules =
        HasValidInboundAllowRule(rules, L"PeerBolt TCP", NET_FW_IP_PROTOCOL_TCP, L"41330") &&
        HasValidInboundAllowRule(rules, L"PeerBolt UDP", NET_FW_IP_PROTOCOL_UDP, L"41318");

    rules->Release();
    fw_policy->Release();
    if (co_initialized) CoUninitialize();

    return has_helper_rules || has_com_or_bat_rules;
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

    const bool tcp_ok = AddSingleFirewallRule(
        rules,
        L"PeerBolt TCP",
        L"PeerBolt direct device-to-device transfer",
        exe_path,
        NET_FW_IP_PROTOCOL_TCP,
        L"41330-41349",
        L"LocalSubnet,169.254.0.0/16,fe80::/10");

    const bool udp_ok = AddSingleFirewallRule(
        rules,
        L"PeerBolt UDP",
        L"PeerBolt discovery beacons and mDNS",
        exe_path,
        NET_FW_IP_PROTOCOL_UDP,
        L"5353,41318",
        L"LocalSubnet,169.254.0.0/16,fe80::/10");

    rules->Release();
    fw_policy->Release();
    if (co_initialized) CoUninitialize();

    return tcp_ok && udp_ok;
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
} // namespace peerbolt

// MARK: - C-ABI Exports for FFI Integration

extern "C" {

char* win_dpapi_wrap(const char* raw_hex) {
    if (!raw_hex) return nullptr;
    std::string res = peerbolt::windows::DpapiWrapHex(raw_hex);
    if (res.empty()) return nullptr;
    char* out = static_cast<char*>(malloc(res.length() + 1));
    if (out) {
        memcpy(out, res.c_str(), res.length() + 1);
    }
    return out;
}

char* win_dpapi_unwrap(const char* wrapped_hex) {
    if (!wrapped_hex) return nullptr;
    std::string res = peerbolt::windows::DpapiUnwrapHex(wrapped_hex);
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
    peerbolt::windows::SetTransferPowerLock(enable != 0);
    return 0;
}

int win_check_firewall_rules() {
    return peerbolt::windows::CheckFirewallRulesExist() ? 1 : 0;
}

int win_fix_firewall_rules(const wchar_t* bat_path) {
    if (!bat_path) return -1;
    return peerbolt::windows::LaunchElevatedFirewallSetup(bat_path) ? 0 : -1;
}

}

