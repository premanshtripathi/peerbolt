// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//
//  firewall_and_dpapi_plugin.h
//  PeerBolt Windows Native Platform Helper (§5.1, §8.3 & Appendix C.4).
//

#pragma once

#include <string>
#include <vector>
#include <cstdint>

namespace peerbolt {
namespace windows {

// DPAPI Key Wrapping (§5.1)
bool DpapiWrap(const uint8_t* raw_key, size_t len, std::vector<uint8_t>& out_blob);
bool DpapiUnwrap(const uint8_t* blob, size_t len, std::vector<uint8_t>& out_key);
std::string DpapiWrapHex(const std::string& raw_key_hex);
std::string DpapiUnwrapHex(const std::string& wrapped_hex);

// Power Lock Helper (§8.3)
void SetTransferPowerLock(bool enable);

// Firewall Verification & Elevated Launcher (§8.3 & Appendix C.4)
bool CheckFirewallRulesExist();
bool AddScopedFirewallRulesCom(const std::wstring& exe_path);
bool LaunchElevatedFirewallSetup(const std::wstring& bat_path);

} // namespace windows
} // namespace peerbolt

extern "C" {
    __declspec(dllexport) char* win_dpapi_wrap(const char* raw_hex);
    __declspec(dllexport) char* win_dpapi_unwrap(const char* wrapped_hex);
    __declspec(dllexport) void win_free_string(char* str);
    __declspec(dllexport) int win_set_power_lock(int enable);
    __declspec(dllexport) int win_check_firewall_rules();
    __declspec(dllexport) int win_fix_firewall_rules(const wchar_t* bat_path);
}

