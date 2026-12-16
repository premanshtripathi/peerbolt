// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//
//  linux_platform_plugin.h
//  PeerBolt Linux Native Platform Helper (§5.1, §8.5 & Appendix C.5).
//

#pragma once

#include <string>
#include <vector>
#include <cstdint>

namespace peerbolt {
namespace linux_platform {

// systemd-logind Sleep Inhibitor (§8.5)
int InhibitSleep(const std::string& who = "PeerBolt", const std::string& why = "File transfer in progress");
void ReleaseSleepInhibit(int fd);

// NetworkManager D-Bus Hotspot Activation (§8.5)
bool ActivateNmHotspot(const std::string& ssid, const std::string& psk, const std::string& band = "a");

// Secure File Fallback Storage for Identity Key ($XDG_DATA_HOME/peerbolt/identity.key 0600 §5.1, §8.5)
std::string GetIdentityKeyFilePath();
bool SaveIdentityKey0600(const uint8_t* raw_key, size_t len);
bool LoadIdentityKey0600(std::vector<uint8_t>& out_key);
std::string SaveIdentityKeyHex(const std::string& hex_key);
std::string LoadIdentityKeyHex();

} // namespace linux_platform
} // namespace peerbolt

extern "C" {
    int linux_inhibit_sleep();
    void linux_release_sleep_inhibit(int fd);
    int linux_activate_hotspot(const char* ssid, const char* psk);
    char* linux_save_identity_key(const char* hex_key);
    char* linux_load_identity_key();
    void linux_free_string(char* s);
}

