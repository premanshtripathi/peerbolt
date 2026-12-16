// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Android MediaStore raw file descriptor and network bridge adapter (§8.2, §9.4, Appendix C.2).
//!
//! Enables zero-copy, direct file descriptor positional writes from Rust into
//! Android `MediaStore.Downloads` or SAF trees without bouncing buffers through JNI,
//! as well as Android NDK socket-to-network binding (`android_setsocknetwork`) and
//! local network blocked diagnostics (`android_getnetworkblockedreason`).

use std::sync::Mutex;

#[cfg(unix)]
use pb_storage::error::StorageError;
#[cfg(unix)]
use pb_storage::sink::{DurabilityMode, RawFdFileSink};
#[cfg(unix)]
use std::path::PathBuf;

use crate::types::FfiCoreError;

/// Blocked reason flag indicating `ACCESS_LOCAL_NETWORK` permission is denied (Android 17+ / API 37 §8.2).
pub const ANDROID_NETWORK_BLOCKED_REASON_LNP: u32 = 1;

/// Binds an existing socket descriptor to a designated Android `Network` handle (§8.2 & Appendix C.2).
///
/// On Android, calls the NDK `android_setsocknetwork(network_handle, socket_fd)` so sockets opened over
/// no-internet Wi-Fi Direct or Local-Only Hotspot links never leak over cellular data.
/// On non-Android targets, validates argument invariants (`socket_fd >= 0`, `network_handle != 0`) and returns `Ok(())`.
pub fn bind_socket_to_android_network(
    network_handle: u64,
    socket_fd: i32,
) -> Result<(), FfiCoreError> {
    if socket_fd < 0 {
        return Err(FfiCoreError {
            code: "INVALID_SOCKET_FD".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.android.invalid_fd".into(),
            detail: Some(format!("Invalid socket fd: {socket_fd}")),
        });
    }
    if network_handle == 0 {
        return Err(FfiCoreError {
            code: "INVALID_NETWORK_HANDLE".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.android.invalid_network".into(),
            detail: Some("Network handle cannot be 0".into()),
        });
    }

    #[cfg(target_os = "android")]
    {
        #[link(name = "android")]
        extern "C" {
            fn android_setsocknetwork(network: u64, fd: i32) -> i32;
        }
        let ret = unsafe { android_setsocknetwork(network_handle, socket_fd) };
        if ret != 0 {
            let err = std::io::Error::last_os_error();
            return Err(FfiCoreError {
                code: "SET_SOCK_NETWORK_FAILED".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.android.set_sock_network".into(),
                detail: Some(format!("android_setsocknetwork returned {ret}: {err}")),
            });
        }
    }

    Ok(())
}

/// Checks the network blocked reason for a socket (Android 17+ / API 37 §8.2).
///
/// Returns `0` on non-Android or when unblocked, and returns `1` (`ANDROID_NETWORK_BLOCKED_REASON_LNP`)
/// when `ACCESS_LOCAL_NETWORK` is denied. Dynamically resolves symbol to avoid link errors on older NDKs.
pub fn check_android_network_blocked_reason(socket_fd: i32) -> u32 {
    if socket_fd < 0 {
        return 0;
    }

    #[cfg(target_os = "android")]
    {
        type GetBlockedReasonFn = unsafe extern "C" fn(i32) -> u32;
        static GET_REASON: std::sync::OnceLock<Option<GetBlockedReasonFn>> =
            std::sync::OnceLock::new();
        let fn_ptr = GET_REASON.get_or_init(|| unsafe {
            let sym = libc::dlsym(
                libc::RTLD_DEFAULT,
                b"android_getnetworkblockedreason\0".as_ptr() as *const libc::c_char,
            );
            if sym.is_null() {
                None
            } else {
                Some(std::mem::transmute(sym))
            }
        });

        if let Some(f) = fn_ptr {
            unsafe { f(socket_fd) }
        } else {
            0
        }
    }

    #[cfg(not(target_os = "android"))]
    {
        0
    }
}

/// Callback for requesting a detached file descriptor from Kotlin given a relative path and size (§8.2).
pub type AndroidOpenFdCallback =
    Box<dyn Fn(&str, u64) -> Result<i32, FfiCoreError> + Send + Sync + 'static>;

/// Callback invoked when a file descriptor has been finalized so Kotlin can clear `IS_PENDING = 0`.
pub type AndroidFinalizeFdCallback =
    Box<dyn Fn(&str, bool) -> Result<(), FfiCoreError> + Send + Sync + 'static>;

struct AndroidCallbacks {
    open_fd: Option<AndroidOpenFdCallback>,
    finalize_fd: Option<AndroidFinalizeFdCallback>,
}

static ANDROID_CALLBACKS: Mutex<AndroidCallbacks> = Mutex::new(AndroidCallbacks {
    open_fd: None,
    finalize_fd: None,
});

/// Registers platform callbacks for Android MediaStore file descriptor provision and finalization.
pub fn register_android_fd_callbacks(
    open_fd: AndroidOpenFdCallback,
    finalize_fd: AndroidFinalizeFdCallback,
) {
    let mut guard = ANDROID_CALLBACKS.lock().unwrap();
    guard.open_fd = Some(open_fd);
    guard.finalize_fd = Some(finalize_fd);
}

/// Invokes the registered Android open-FD callback to request a detached descriptor for `rel_path`.
pub fn request_android_fd(rel_path: &str, size_bytes: u64) -> Result<i32, FfiCoreError> {
    let guard = ANDROID_CALLBACKS.lock().unwrap();
    if let Some(ref cb) = guard.open_fd {
        cb(rel_path, size_bytes)
    } else {
        Err(FfiCoreError {
            code: "ANDROID_CB_NOT_REGISTERED".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.android.no_callback".into(),
            detail: Some("Android OpenFdCallback has not been registered".into()),
        })
    }
}

/// Invokes the registered Android finalize-FD callback to clear `IS_PENDING = 0`.
pub fn notify_android_finalize(rel_path: &str, success: bool) -> Result<(), FfiCoreError> {
    let guard = ANDROID_CALLBACKS.lock().unwrap();
    if let Some(ref cb) = guard.finalize_fd {
        cb(rel_path, success)
    } else {
        Err(FfiCoreError {
            code: "ANDROID_CB_NOT_REGISTERED".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.android.no_callback".into(),
            detail: Some("Android FinalizeFdCallback has not been registered".into()),
        })
    }
}

/// Creates a `RawFdFileSink` wrapping an owned file descriptor returned from `detachFd()`.
///
/// # Safety
/// The caller must ensure that `fd` is a valid, open file descriptor with exclusive ownership.
#[cfg(unix)]
pub unsafe fn create_raw_fd_sink(
    fd: std::os::unix::io::RawFd,
    durability: DurabilityMode,
    finalize_cb: Box<dyn FnOnce() -> Result<PathBuf, StorageError> + Send + Sync>,
) -> RawFdFileSink {
    // SAFETY: Transferred from caller
    unsafe { RawFdFileSink::from_raw_fd(fd, durability, finalize_cb) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_android_bridge_callbacks() {
        register_android_fd_callbacks(
            Box::new(|path, size| {
                if path == "valid.bin" && size == 1024 {
                    Ok(42)
                } else {
                    Err(FfiCoreError {
                        code: "NOT_FOUND".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.not_found".into(),
                        detail: None,
                    })
                }
            }),
            Box::new(|path, success| {
                if path == "valid.bin" && success {
                    Ok(())
                } else {
                    Err(FfiCoreError {
                        code: "FINALIZE_FAIL".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.finalize".into(),
                        detail: None,
                    })
                }
            }),
        );

        let fd = request_android_fd("valid.bin", 1024).expect("request fd");
        assert_eq!(fd, 42);

        assert!(request_android_fd("invalid.bin", 100).is_err());

        assert!(notify_android_finalize("valid.bin", true).is_ok());
        assert!(notify_android_finalize("valid.bin", false).is_err());
    }

    #[test]
    fn test_android_network_binding_and_blocked_reason() {
        // Valid arguments: fd >= 0 and network_handle != 0
        assert!(bind_socket_to_android_network(12345678, 10).is_ok());

        // Negative socket FD must be rejected
        let bad_fd = bind_socket_to_android_network(12345678, -1);
        assert!(bad_fd.is_err());
        assert_eq!(bad_fd.unwrap_err().code, "INVALID_SOCKET_FD");

        // Zero network handle must be rejected
        let bad_net = bind_socket_to_android_network(0, 10);
        assert!(bad_net.is_err());
        assert_eq!(bad_net.unwrap_err().code, "INVALID_NETWORK_HANDLE");

        // Blocked reason should return 0 when unblocked or on non-Android
        assert_eq!(check_android_network_blocked_reason(10), 0);
        assert_eq!(check_android_network_blocked_reason(-1), 0);
    }
}
