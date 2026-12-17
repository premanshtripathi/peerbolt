// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//
//  linux_platform_plugin.cc
//  PeerBolt Linux Native Platform Helper (§5.1, §8.5 & Appendix C.5).
//

#include "linux_platform_plugin.h"

#include <sys/types.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/wait.h>
#include <dlfcn.h>
#include <cstdlib>
#include <cstring>
#include <sstream>
#include <iomanip>
#include <iostream>

namespace peerbolt {
namespace linux_platform {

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

// Function pointer definitions for dynamic libdbus-1 loading
typedef void* DBusConnection;
typedef void* DBusMessage;
typedef void* DBusMessageIter;
typedef void* DBusError;

typedef DBusConnection* (*FnDBusBusGet)(int type, void* error);
typedef void (*FnDBusErrorInit)(void* error);
typedef void (*FnDBusErrorFree)(void* error);
typedef DBusMessage* (*FnDBusMessageNewMethodCall)(const char*, const char*, const char*, const char*);
typedef void (*FnDBusMessageIterInitAppend)(DBusMessage*, void*);
typedef int (*FnDBusMessageIterAppendBasic)(void*, int, const void*);
typedef DBusMessage* (*FnDBusConnectionSendWithReplyAndBlock)(DBusConnection*, DBusMessage*, int, void*);
typedef void (*FnDBusMessageUnref)(DBusMessage*);
typedef int (*FnDBusMessageIterInit)(DBusMessage*, void*);
typedef void (*FnDBusMessageIterGetBasic)(void*, void*);
typedef void (*FnDBusConnectionUnref)(DBusConnection*);

struct DBusApi {
    void* handle = nullptr;
    FnDBusBusGet bus_get = nullptr;
    FnDBusErrorInit error_init = nullptr;
    FnDBusErrorFree error_free = nullptr;
    FnDBusMessageNewMethodCall message_new = nullptr;
    FnDBusMessageIterInitAppend iter_init_append = nullptr;
    FnDBusMessageIterAppendBasic iter_append_basic = nullptr;
    FnDBusConnectionSendWithReplyAndBlock send_and_block = nullptr;
    FnDBusMessageUnref message_unref = nullptr;
    FnDBusMessageIterInit iter_init = nullptr;
    FnDBusMessageIterGetBasic iter_get_basic = nullptr;
    FnDBusConnectionUnref connection_unref = nullptr;

    bool Load() {
        if (handle) return true;
        handle = dlopen("libdbus-1.so.3", RTLD_LAZY);
        if (!handle) {
            handle = dlopen("libdbus-1.so", RTLD_LAZY);
        }
        if (!handle) return false;

        bus_get = reinterpret_cast<FnDBusBusGet>(dlsym(handle, "dbus_bus_get"));
        error_init = reinterpret_cast<FnDBusErrorInit>(dlsym(handle, "dbus_error_init"));
        error_free = reinterpret_cast<FnDBusErrorFree>(dlsym(handle, "dbus_error_free"));
        message_new = reinterpret_cast<FnDBusMessageNewMethodCall>(dlsym(handle, "dbus_message_new_method_call"));
        iter_init_append = reinterpret_cast<FnDBusMessageIterInitAppend>(dlsym(handle, "dbus_message_iter_init_append"));
        iter_append_basic = reinterpret_cast<FnDBusMessageIterAppendBasic>(dlsym(handle, "dbus_message_iter_append_basic"));
        send_and_block = reinterpret_cast<FnDBusConnectionSendWithReplyAndBlock>(dlsym(handle, "dbus_connection_send_with_reply_and_block"));
        message_unref = reinterpret_cast<FnDBusMessageUnref>(dlsym(handle, "dbus_message_unref"));
        iter_init = reinterpret_cast<FnDBusMessageIterInit>(dlsym(handle, "dbus_message_iter_init"));
        iter_get_basic = reinterpret_cast<FnDBusMessageIterGetBasic>(dlsym(handle, "dbus_message_iter_get_basic"));
        connection_unref = reinterpret_cast<FnDBusConnectionUnref>(dlsym(handle, "dbus_connection_unref"));

        return bus_get && message_new && send_and_block;
    }
};

static DBusApi g_dbus;

void EnsureDirExists(const std::string& path, mode_t mode) {
    std::string current;
    for (size_t i = 0; i < path.length(); ++i) {
        if (path[i] == '/' && !current.empty()) {
            mkdir(current.c_str(), mode);
        }
        current += path[i];
    }
    if (!current.empty()) {
        mkdir(current.c_str(), mode);
    }
}

} // namespace

// MARK: - systemd-logind Sleep Inhibitor (§8.5)

int InhibitSleep(const std::string& who, const std::string& why) {
    if (!g_dbus.Load()) {
        return -1;
    }

    // DBUS_BUS_SYSTEM = 1
    // Struct DBusError has 2 pointers + 2 ints
    char error_buf[256];
    memset(error_buf, 0, sizeof(error_buf));
    g_dbus.error_init(error_buf);

    DBusConnection* conn = g_dbus.bus_get(1, error_buf);
    if (!conn) {
        g_dbus.error_free(error_buf);
        return -1;
    }

    // Call org.freedesktop.login1.Manager.Inhibit("sleep", who, why, "block")
    DBusMessage* msg = g_dbus.message_new(
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
        "Inhibit"
    );

    if (!msg) {
        g_dbus.connection_unref(conn);
        return -1;
    }

    const char* what_str = "sleep";
    const char* who_str = who.c_str();
    const char* why_str = why.c_str();
    const char* mode_str = "block";

    // DBUS_TYPE_STRING = 's' (115)
    char iter_buf[128];
    g_dbus.iter_init_append(msg, iter_buf);
    g_dbus.iter_append_basic(iter_buf, 115, &what_str);
    g_dbus.iter_append_basic(iter_buf, 115, &who_str);
    g_dbus.iter_append_basic(iter_buf, 115, &why_str);
    g_dbus.iter_append_basic(iter_buf, 115, &mode_str);

    DBusMessage* reply = g_dbus.send_and_block(conn, msg, 5000, error_buf);
    g_dbus.message_unref(msg);

    int fd = -1;
    if (reply) {
        char reply_iter[128];
        if (g_dbus.iter_init(reply, reply_iter)) {
            // DBUS_TYPE_UNIX_FD = 'h' (104)
            g_dbus.iter_get_basic(reply_iter, &fd);
        }
        g_dbus.message_unref(reply);
    }

    g_dbus.error_free(error_buf);
    g_dbus.connection_unref(conn);

    return fd;
}

void ReleaseSleepInhibit(int fd) {
    if (fd >= 0) {
        close(fd);
    }
}

// MARK: - NetworkManager D-Bus Hotspot Activation (§8.5)

bool ActivateNmHotspot(const std::string& ssid, const std::string& psk, const std::string& band) {
    // Validate inputs and spawn nmcli directly via execvp (no shell interpolation, CWE-78 safe).
    auto isSafeArg = [](const std::string& s, size_t minLen, size_t maxLen) {
        if (s.size() < minLen || s.size() > maxLen) return false;
        for (unsigned char c : s) {
            if (c < 0x20 || c == 0x7f) return false;
        }
        return true;
    };
    if (!isSafeArg(ssid, 1, 32) || !isSafeArg(psk, 8, 63)) {
        return false;
    }
    if (!band.empty() && band != "a" && band != "bg") {
        return false;
    }

    pid_t pid = fork();
    if (pid < 0) {
        return false;
    }
    if (pid == 0) {
        int devnull = open("/dev/null", O_WRONLY);
        if (devnull >= 0) {
            dup2(devnull, STDOUT_FILENO);
            dup2(devnull, STDERR_FILENO);
            close(devnull);
        }
        std::vector<char*> argv;
        argv.push_back(const_cast<char*>("nmcli"));
        argv.push_back(const_cast<char*>("device"));
        argv.push_back(const_cast<char*>("wifi"));
        argv.push_back(const_cast<char*>("hotspot"));
        argv.push_back(const_cast<char*>("ssid"));
        argv.push_back(const_cast<char*>(ssid.c_str()));
        argv.push_back(const_cast<char*>("password"));
        argv.push_back(const_cast<char*>(psk.c_str()));
        if (band == "a" || band == "bg") {
            argv.push_back(const_cast<char*>("band"));
            argv.push_back(const_cast<char*>(band.c_str()));
        }
        argv.push_back(nullptr);
        execvp("nmcli", argv.data());
        _exit(127);
    }

    int status = 0;
    if (waitpid(pid, &status, 0) < 0) {
        return false;
    }
    return WIFEXITED(status) && WEXITSTATUS(status) == 0;
}

// MARK: - Secure Identity Key File Storage ($XDG_DATA_HOME 0600 §5.1, §8.5)

std::string GetIdentityKeyFilePath() {
    const char* xdg_data_home = getenv("XDG_DATA_HOME");
    std::string base_dir;
    if (xdg_data_home && xdg_data_home[0] != '\0') {
        base_dir = xdg_data_home;
    } else {
        const char* home = getenv("HOME");
        if (home && home[0] != '\0') {
            base_dir = std::string(home) + "/.local/share";
        } else {
            base_dir = "/tmp";
        }
    }

    std::string pb_dir = base_dir + "/peerbolt";
    // Ensure directory and all parents exist with 0700 permissions
    EnsureDirExists(pb_dir, 0700);

    return pb_dir + "/identity.key";
}

bool SaveIdentityKey0600(const uint8_t* raw_key, size_t len) {
    if (!raw_key || len != 32) return false;

    std::string path = GetIdentityKeyFilePath();
    // Open with strict 0600 permissions
    int fd = open(path.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
    if (fd < 0) {
        return false;
    }

    // Enforce 0600 permissions even if file existed before
    fchmod(fd, 0600);

    ssize_t written = write(fd, raw_key, len);
    fdatasync(fd);
    close(fd);

    return written == static_cast<ssize_t>(len);
}

bool LoadIdentityKey0600(std::vector<uint8_t>& out_key) {
    std::string path = GetIdentityKeyFilePath();
    int fd = open(path.c_str(), O_RDONLY);
    if (fd < 0) {
        return false;
    }

    struct stat st;
    if (fstat(fd, &st) != 0) {
        close(fd);
        return false;
    }

    // Verify file size is 32 bytes
    if (st.st_size != 32) {
        close(fd);
        return false;
    }

    // Verify file permissions: warn/reject if permissions allow group or other access
    mode_t permissions = st.st_mode & 0777;
    if ((permissions & 0077) != 0) {
        std::cerr << "[PeerBolt] Warning: identity.key permissions ("
                  << std::oct << permissions << std::dec
                  << ") are too loose, fixing to 0600" << std::endl;
        fchmod(fd, 0600);
    }

    out_key.resize(32);
    ssize_t bytes_read = read(fd, out_key.data(), 32);
    close(fd);

    return bytes_read == 32;
}

std::string SaveIdentityKeyHex(const std::string& hex_key) {
    auto bytes = HexToBytes(hex_key);
    if (bytes.size() != 32) return "";
    if (!SaveIdentityKey0600(bytes.data(), bytes.size())) {
        return "";
    }
    return BytesToHex(bytes.data(), bytes.size());
}

std::string LoadIdentityKeyHex() {
    std::vector<uint8_t> key;
    if (!LoadIdentityKey0600(key)) {
        return "";
    }
    return BytesToHex(key.data(), key.size());
}

} // namespace linux_platform
} // namespace peerbolt

// MARK: - C-ABI Exports for FFI Integration

extern "C" {

int linux_inhibit_sleep() {
    return peerbolt::linux_platform::InhibitSleep("PeerBolt", "File transfer in progress");
}

void linux_release_sleep_inhibit(int fd) {
    peerbolt::linux_platform::ReleaseSleepInhibit(fd);
}

int linux_activate_hotspot(const char* ssid, const char* psk) {
    if (!ssid || !psk) return -1;
    return peerbolt::linux_platform::ActivateNmHotspot(ssid, psk, "a") ? 0 : -1;
}

char* linux_save_identity_key(const char* hex_key) {
    if (!hex_key) return nullptr;
    std::string res = peerbolt::linux_platform::SaveIdentityKeyHex(hex_key);
    if (res.empty()) return nullptr;
    char* out = static_cast<char*>(malloc(res.length() + 1));
    if (out) {
        memcpy(out, res.c_str(), res.length() + 1);
    }
    return out;
}

char* linux_load_identity_key() {
    std::string res = peerbolt::linux_platform::LoadIdentityKeyHex();
    if (res.empty()) return nullptr;
    char* out = static_cast<char*>(malloc(res.length() + 1));
    if (out) {
        memcpy(out, res.c_str(), res.length() + 1);
    }
    return out;
}

void linux_free_string(char* s) {
    if (s) {
        free(s);
    }
}

}
