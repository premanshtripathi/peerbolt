// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! C-ABI (`extern "C"`) FFI boundary for Peerbolt.
//!
//! Provides zero-codegen C-linkage entrypoints for direct invocation via `dart:ffi`
//! or other foreign languages without depending on external code generators.
//!
//! Every `extern "C"` function wraps its execution in [`std::panic::catch_unwind`]
//! to ensure panics never unwind across the C-ABI boundary into foreign code.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::catch_unwind;
use std::path::PathBuf;
use std::sync::Arc;

use pb_storage::SourceInput;
use serde::Deserialize;

use crate::api;
use crate::types::{
    FfiCollisionPolicy, FfiCoreError, FfiEngineConfig, FfiTrustLevel, FfiVisibilityMode,
};

fn panic_error_json() -> *mut c_char {
    let err = serde_json::json!({
        "err": FfiCoreError {
            code: "PANIC".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.panic".into(),
            detail: Some("A Rust panic occurred across the C-ABI boundary".into()),
        }
    });
    to_json_c_string(&err)
}

fn to_json_c_string<T: serde::Serialize>(val: &T) -> *mut c_char {
    match serde_json::to_string(val) {
        Ok(s) => match CString::new(s) {
            Ok(c) => c.into_raw(),
            Err(_) => std::ptr::null_mut(),
        },
        Err(_) => std::ptr::null_mut(),
    }
}

unsafe fn parse_c_str<'a>(ptr: *const c_char) -> Result<&'a str, FfiCoreError> {
    if ptr.is_null() {
        return Err(FfiCoreError {
            code: "NULL_POINTER".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.null_pointer".into(),
            detail: Some("Null pointer passed for string argument".into()),
        });
    }
    CStr::from_ptr(ptr).to_str().map_err(|e| FfiCoreError {
        code: "INVALID_UTF8".into(),
        wire_code: None,
        retryable: false,
        message_key: "error.invalid_utf8".into(),
        detail: Some(format!("Invalid UTF-8 string: {e}")),
    })
}

#[derive(Deserialize)]
#[serde(untagged)]
enum DeviceClassHelper {
    Str(String),
    Num(u32),
}

impl Default for DeviceClassHelper {
    fn default() -> Self {
        Self::Str("desktop".into())
    }
}

fn default_device_name() -> String {
    "Peerbolt Device".into()
}

fn default_device_class() -> DeviceClassHelper {
    DeviceClassHelper::Str("desktop".into())
}

#[derive(Deserialize)]
struct EngineConfigInput {
    #[serde(default)]
    pub listen_port: u16,
    #[serde(default = "default_device_name")]
    pub device_name: String,
    #[serde(default = "default_device_class")]
    pub device_class: DeviceClassHelper,
    #[serde(default)]
    pub download_dir: String,
    #[serde(default)]
    pub temp_dir: String,
    #[serde(default)]
    pub visibility: FfiVisibilityMode,
    #[serde(default)]
    pub default_collision_policy: FfiCollisionPolicy,
    #[serde(default)]
    identity_key_hex: Option<String>,
    #[serde(default)]
    local_os_version: Option<String>,
    #[serde(default)]
    require_wrapped_identity: bool,
}

impl From<EngineConfigInput> for FfiEngineConfig {
    fn from(input: EngineConfigInput) -> Self {
        let device_class = match input.device_class {
            DeviceClassHelper::Str(s) => s,
            DeviceClassHelper::Num(n) => match n {
                1 => "phone".into(),
                2 => "tablet".into(),
                _ => "desktop".into(),
            },
        };
        let temp_dir = if input.temp_dir.is_empty() {
            format!("{}/.tmp", input.download_dir)
        } else {
            input.temp_dir
        };
        Self {
            listen_port: input.listen_port,
            device_name: input.device_name,
            device_class,
            download_dir: input.download_dir,
            temp_dir,
            visibility: input.visibility,
            default_collision_policy: input.default_collision_policy,
            identity_key_hex: input.identity_key_hex,
            local_os_version: input.local_os_version,
            require_wrapped_identity: input.require_wrapped_identity,
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TargetAddrsHelper {
    Single(String),
    Multiple(Vec<String>),
}

#[derive(Deserialize)]
#[cfg_attr(not(unix), allow(dead_code))]
struct FfiFdSourceItem {
    fd: i32,
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    mtime_ns: i64,
}

#[derive(Deserialize)]
struct SendRequest {
    #[serde(default, alias = "targets", alias = "target")]
    target_addrs: Option<TargetAddrsHelper>,
    #[serde(default, alias = "paths", alias = "files")]
    source_paths: Vec<String>,
    #[serde(default)]
    fd_items: Vec<FfiFdSourceItem>,
    #[serde(default)]
    qr_uri: Option<String>,
    #[serde(default)]
    is_clipboard: bool,
}

#[derive(Deserialize)]
struct SendMemoryBlobRequest {
    #[serde(default, alias = "targets", alias = "target")]
    target_addrs: Option<TargetAddrsHelper>,
    name: String,
    #[serde(default)]
    mtime_ns: i64,
    #[serde(default)]
    qr_uri: Option<String>,
    #[serde(default)]
    is_clipboard: bool,
}

#[derive(Deserialize)]
struct PeerPolicyRequest {
    peer_id: String,
    #[serde(default)]
    auto_accept_files: bool,
    #[serde(default)]
    auto_accept_clipboard: bool,
    #[serde(default)]
    auto_copy_clipboard: bool,
    #[serde(default)]
    max_session_bytes: Option<u64>,
}

#[derive(Deserialize)]
struct AcceptRequest {
    session: u32,
    #[serde(default, alias = "destination_dir", alias = "dest")]
    dest_dir: Option<String>,
    #[serde(default)]
    collision_policy: Option<FfiCollisionPolicy>,
}

#[derive(Deserialize)]
struct QrGenRequest {
    ssid: String,
    psk: String,
    #[serde(default = "default_qr_sec")]
    sec: String,
    ip: String,
    #[serde(default = "default_qr_ttl")]
    ttl_secs: u64,
}

fn default_qr_sec() -> String {
    "wpa2".into()
}

fn default_qr_ttl() -> u64 {
    300
}

/// Safely frees a heap-allocated C string previously returned by `pb-ffi`.
///
/// # Safety
///
/// `ptr` must be a valid pointer allocated by Rust via `CString::into_raw`,
/// or a null pointer (which is a no-op). Calling this with a foreign pointer or
/// calling it more than once on the same pointer causes undefined behavior.
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_free_string(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    let _ = catch_unwind(|| {
        drop(CString::from_raw(ptr));
    });
}

/// Initializes or replaces the process-wide engine singleton from JSON configuration.
///
/// Returns a JSON string: `{"ok": "<peer_id>"}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `config_json` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_engine_init(config_json: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(config_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        let config: FfiEngineConfig = match serde_json::from_str::<EngineConfigInput>(json_str) {
            Ok(cfg) => cfg.into(),
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "CONFIG_PARSE_FAILED".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.config.parse".into(),
                        detail: Some(format!("Failed to parse FfiEngineConfig: {e}")),
                    }
                }))
            }
        };

        match api::engine_init(config) {
            Ok(peer_id) => to_json_c_string(&serde_json::json!({ "ok": peer_id })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Gracefully disposes the process-wide engine singleton (idempotent).
///
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_engine_dispose() -> *mut c_char {
    let result = catch_unwind(|| match api::engine_dispose() {
        Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Returns the local TCP listener port of the process-wide engine, or `-1` on error.
///
/// # Safety
///
/// This function is safe to call from any thread and does not allocate strings.
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_engine_local_port() -> i32 {
    let result = catch_unwind(|| match api::engine_local_port() {
        Ok(port) => port as i32,
        Err(_) => -1,
    });

    result.unwrap_or(-1)
}

/// Starts local discovery services (mDNS and UDP beacons).
///
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_start_discovery() -> *mut c_char {
    let result = catch_unwind(|| match api::start_discovery() {
        Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Stops local discovery services.
///
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_stop_discovery() -> *mut c_char {
    let result = catch_unwind(|| match api::stop_discovery() {
        Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Updates peer visibility mode and optional expiration duration.
///
/// `mode_u8`: 0 = Everyone, 1 = Contacts, 2 = Hidden.
/// `duration_secs`: 0 for indefinite, or number of seconds.
///
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_set_visibility(mode_u8: u8, duration_secs: u64) -> *mut c_char {
    let result = catch_unwind(|| {
        let mode = match mode_u8 {
            0 => FfiVisibilityMode::Everyone,
            1 => FfiVisibilityMode::Contacts,
            2 => FfiVisibilityMode::Hidden,
            _ => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "INVALID_VISIBILITY_MODE".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.visibility.invalid".into(),
                        detail: Some(format!("Invalid visibility mode code: {mode_u8}")),
                    }
                }))
            }
        };

        let duration = if duration_secs == 0 {
            None
        } else {
            Some(duration_secs)
        };

        match api::set_visibility(mode, duration) {
            Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Scans local network interfaces and returns their classification.
///
/// Returns a JSON string: `{"ok": [FfiInterfaceInfo, ...]}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_scan_interfaces() -> *mut c_char {
    let result = catch_unwind(|| match api::scan_local_interfaces() {
        Ok(ifaces) => to_json_c_string(&serde_json::json!({ "ok": ifaces })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Initiates an outgoing file transfer session.
///
/// Expects JSON: `{"target_addrs": ["..."], "source_paths": ["..."], "qr_uri": "..."}`.
/// Returns a JSON string: `{"ok": <session_handle>}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `request_json` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_send_to_peer(request_json: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(request_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        let req: SendRequest = match serde_json::from_str(json_str) {
            Ok(r) => r,
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "REQUEST_PARSE_FAILED".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.request.parse".into(),
                        detail: Some(format!("Failed to parse SendRequest: {e}")),
                    }
                }))
            }
        };

        let target_addrs = match req.target_addrs {
            Some(TargetAddrsHelper::Single(s)) => vec![s],
            Some(TargetAddrsHelper::Multiple(v)) => v,
            None => Vec::new(),
        };

        // Take ownership of all detached Unix FDs IMMEDIATELY so any subsequent validation
        // or engine error drops and closes every FD cleanly with zero descriptor leaks.
        let mut inputs: Vec<SourceInput> =
            Vec::with_capacity(req.source_paths.len().saturating_add(req.fd_items.len()));
        for p in req.source_paths {
            inputs.push(SourceInput::Path(PathBuf::from(p)));
        }

        #[cfg(unix)]
        {
            use std::os::unix::io::FromRawFd;
            let mut invalid_fd: Option<i32> = None;
            let mut duplicate_fd: Option<i32> = None;
            let mut seen_fds = std::collections::HashSet::with_capacity(req.fd_items.len());
            for item in req.fd_items {
                if item.fd < 0 {
                    invalid_fd = Some(item.fd);
                    continue;
                }
                if !seen_fds.insert(item.fd) {
                    duplicate_fd = Some(item.fd);
                    continue;
                }
                // SAFETY: Caller detached exclusive ownership of unique `item.fd` via `detachFd()`.
                // Wrapping immediately into `Arc<File>` guarantees deterministic close on drop.
                let file = unsafe { std::fs::File::from_raw_fd(item.fd) };
                inputs.push(SourceInput::RawFd {
                    file: Arc::new(file),
                    name: item.name,
                    size_hint: item.size,
                    mtime_ns: item.mtime_ns,
                });
            }
            if let Some(dup) = duplicate_fd {
                drop(inputs);
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "DUPLICATE_RAW_FD".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.source.invalid_fd".into(),
                        detail: Some(format!("Duplicate file descriptor in batch: {dup}")),
                    }
                }));
            }
            if let Some(bad) = invalid_fd {
                drop(inputs);
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "INVALID_RAW_FD".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.source.invalid_fd".into(),
                        detail: Some(format!("Invalid negative file descriptor: {bad}")),
                    }
                }));
            }
        }

        #[cfg(not(unix))]
        if !req.fd_items.is_empty() {
            return to_json_c_string(&serde_json::json!({
                "err": FfiCoreError {
                    code: "UNSUPPORTED_RAW_FD".into(),
                    wire_code: None,
                    retryable: false,
                    message_key: "error.source.unsupported_fd".into(),
                    detail: Some(
                        "Raw file descriptor sending is only supported on Unix/Android".into(),
                    ),
                }
            }));
        }

        match api::send_inputs_to_peer_with_options(
            target_addrs,
            inputs,
            req.qr_uri,
            req.is_clipboard,
        ) {
            Ok(handle) => to_json_c_string(&serde_json::json!({ "ok": handle })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Initiates an outgoing zero-copy transfer directly from an in-memory byte buffer
/// (e.g., Quick Text or clipboard screenshot) without creating any temporary file on disk.
///
/// Expects JSON metadata: `{"target_addrs": ["..."], "name": "...", "mtime_ns": 0, "qr_uri": null}`.
/// Returns a JSON string: `{"ok": session_handle}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `meta_json` must point to a valid null-terminated UTF-8 C string.
/// When `data_len > 0`, `data_ptr` must be valid for reads of `data_len` bytes.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_send_memory_blob(
    meta_json: *const c_char,
    data_ptr: *const u8,
    data_len: usize,
) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(meta_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        let req: SendMemoryBlobRequest = match serde_json::from_str(json_str) {
            Ok(r) => r,
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "REQUEST_PARSE_FAILED".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.request.parse".into(),
                        detail: Some(format!("Failed to parse SendMemoryBlobRequest: {e}")),
                    }
                }))
            }
        };

        let payload: Arc<[u8]> = if data_len == 0 {
            Arc::from([])
        } else if data_ptr.is_null() {
            return to_json_c_string(&serde_json::json!({
                "err": FfiCoreError {
                    code: "NULL_DATA_PTR".into(),
                    wire_code: None,
                    retryable: false,
                    message_key: "error.request.null_data".into(),
                    detail: Some("Non-zero data_len passed with null data_ptr".into()),
                }
            }));
        } else {
            // SAFETY: Caller guarantees `data_ptr` is valid for `data_len` bytes for this call.
            let slice = unsafe { std::slice::from_raw_parts(data_ptr, data_len) };
            Arc::from(slice)
        };

        let target_addrs = match req.target_addrs {
            Some(TargetAddrsHelper::Single(s)) => vec![s],
            Some(TargetAddrsHelper::Multiple(v)) => v,
            None => Vec::new(),
        };

        let inputs = vec![SourceInput::Memory {
            name: req.name,
            data: payload,
            mtime_ns: req.mtime_ns,
        }];

        match api::send_inputs_to_peer_with_options(
            target_addrs,
            inputs,
            req.qr_uri,
            req.is_clipboard,
        ) {
            Ok(handle) => to_json_c_string(&serde_json::json!({ "ok": handle })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Accepts an incoming file transfer offer.
///
/// Expects JSON: `{"session": 1, "dest_dir": "...", "collision_policy": "AutoRename"}`.
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `request_json` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_accept_offer(request_json: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(request_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        let req: AcceptRequest = match serde_json::from_str(json_str) {
            Ok(r) => r,
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "REQUEST_PARSE_FAILED".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.request.parse".into(),
                        detail: Some(format!("Failed to parse AcceptRequest: {e}")),
                    }
                }))
            }
        };

        let policy = req
            .collision_policy
            .unwrap_or(FfiCollisionPolicy::AutoRename);
        match api::accept_offer(req.session, req.dest_dir, policy) {
            Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Declines an incoming file transfer offer, with optional peer blocking.
///
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_decline_offer(session: u32, block_peer: bool) -> *mut c_char {
    let result = catch_unwind(|| match api::decline_offer(session, block_peer) {
        Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Submits user SAS confirmation for the designated session.
///
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_confirm_sas(session: u32, matches: bool) -> *mut c_char {
    let result = catch_unwind(|| match api::confirm_sas(session, matches) {
        Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Cancels an active file transfer session.
///
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_cancel_session(session: u32, delete_partial: bool) -> *mut c_char {
    let result = catch_unwind(|| match api::cancel_session(session, delete_partial) {
        Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Generates a single-use QR pairing payload URI string.
///
/// Expects JSON: `{"ssid": "...", "psk": "...", "sec": "wpa2", "ip": "...", "ttl_secs": 300}`.
/// Returns a JSON string: `{"ok": "<uri>"}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `request_json` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_generate_qr_uri(request_json: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(request_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        let req: QrGenRequest = match serde_json::from_str(json_str) {
            Ok(r) => r,
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "REQUEST_PARSE_FAILED".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.request.parse".into(),
                        detail: Some(format!("Failed to parse QrGenRequest: {e}")),
                    }
                }))
            }
        };

        match api::generate_qr_uri(req.ssid, req.psk, req.sec, req.ip, req.ttl_secs) {
            Ok(uri) => to_json_c_string(&serde_json::json!({ "ok": uri })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Parses an `peerbolt://j?...` QR pairing URI into structured parameters.
///
/// Returns a JSON string: `{"ok": FfiQrInfo}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `uri` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_parse_qr_uri(uri: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let uri_str = match parse_c_str(uri) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        match api::parse_qr_uri(uri_str.to_string()) {
            Ok(info) => to_json_c_string(&serde_json::json!({ "ok": info })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Non-blocking drain of the next available discrete event.
///
/// Returns `null` if no event is queued, or a JSON string representing `FfiEngineEvent`.
///
/// # Safety
///
/// If non-null, the returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_poll_next_event() -> *mut c_char {
    let result = catch_unwind(|| {
        api::poll_next_event()
            .map(|evt| to_json_c_string(&evt))
            .unwrap_or(std::ptr::null_mut())
    });

    result.unwrap_or(std::ptr::null_mut())
}

/// Non-blocking read of the latest 10 Hz progress tick.
///
/// Returns `null` if idle, or a JSON string representing `FfiProgressTick`.
///
/// # Safety
///
/// If non-null, the returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_latest_progress_tick() -> *mut c_char {
    let result = catch_unwind(|| {
        api::latest_progress_tick()
            .map(|tick| to_json_c_string(&tick))
            .unwrap_or(std::ptr::null_mut())
    });

    result.unwrap_or(std::ptr::null_mut())
}

/// Exports recorded diagnostics buffer as formatted JSON.
///
/// Returns a JSON string: `{"ok": <diagnostics_array_or_object>}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_get_diagnostics() -> *mut c_char {
    let result = catch_unwind(|| match api::get_diagnostics_json() {
        Ok(json_str) => match serde_json::from_str::<serde_json::Value>(&json_str) {
            Ok(val) => to_json_c_string(&serde_json::json!({ "ok": val })),
            Err(_) => to_json_c_string(&serde_json::json!({ "ok": json_str })),
        },
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Lists all trusted peer records.
///
/// Returns a JSON string: `{"ok": [FfiTrustedPeer, ...]}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_list_trusted_peers() -> *mut c_char {
    let result = catch_unwind(|| match api::list_trusted_peers() {
        Ok(peers) => to_json_c_string(&serde_json::json!({ "ok": peers })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Sets or updates the trust classification level for a peer.
///
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `peer_id` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_set_peer_trust(
    peer_id: *const c_char,
    level_u8: u8,
) -> *mut c_char {
    let result = catch_unwind(|| {
        let peer_id_str = match parse_c_str(peer_id) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        let level = match FfiTrustLevel::try_from(level_u8) {
            Ok(l) => l,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        match api::set_peer_trust(peer_id_str.to_string(), level) {
            Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Updates granular per-device auto-accept & clipboard policy toggles for a peer.
///
/// Expects JSON: `{"peer_id":"...","auto_accept_files":true,"auto_accept_clipboard":false,"auto_copy_clipboard":false,"max_session_bytes":null}`.
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `request_json` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_set_peer_policy(request_json: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(request_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };
        let req: PeerPolicyRequest = match serde_json::from_str(json_str) {
            Ok(r) => r,
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "REQUEST_PARSE_FAILED".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.request.parse".into(),
                        detail: Some(format!("Failed to parse PeerPolicyRequest: {e}")),
                    }
                }))
            }
        };
        match api::set_peer_policy(
            req.peer_id,
            req.auto_accept_files,
            req.auto_accept_clipboard,
            req.auto_copy_clipboard,
            req.max_session_bytes,
        ) {
            Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });
    result.unwrap_or_else(|_| panic_error_json())
}

/// Returns the private staging directory for ephemeral clipboard transfers.
///
/// Returns a JSON string: `{"ok": "/path/to/clipboard_pending"}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_clipboard_pending_dir() -> *mut c_char {
    let result = catch_unwind(|| match api::clipboard_pending_dir() {
        Ok(dir) => to_json_c_string(&serde_json::json!({ "ok": dir })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });
    result.unwrap_or_else(|_| panic_error_json())
}

/// Sweeps expired files in `clipboard_pending/` older than `max_age_secs`.
///
/// Returns a JSON string: `{"ok": removed_count}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_sweep_clipboard_pending(max_age_secs: u64) -> *mut c_char {
    let result = catch_unwind(|| match api::sweep_clipboard_pending(max_age_secs) {
        Ok(removed) => to_json_c_string(&serde_json::json!({ "ok": removed })),
        Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
    });
    result.unwrap_or_else(|_| panic_error_json())
}

/// Removes a peer from the trust store.
///
/// Returns a JSON string: `{"ok": bool}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `peer_id` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_forget_peer(peer_id: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let peer_id_str = match parse_c_str(peer_id) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        match api::forget_peer(peer_id_str.to_string()) {
            Ok(removed) => to_json_c_string(&serde_json::json!({ "ok": removed })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Lists incomplete partial transfers and resume journals in `dest_dir`.
///
/// Returns a JSON string: `{"ok": [FfiPartialTransfer, ...]}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `dest_dir` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_list_partial_transfers(dest_dir: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let dest_dir_str = match parse_c_str(dest_dir) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        match api::list_partial_transfers(dest_dir_str.to_string()) {
            Ok(partials) => to_json_c_string(&serde_json::json!({ "ok": partials })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Deletes a partial `.part` file in `dest_dir`.
///
/// Returns a JSON string: `{"ok": true}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `dest_dir` and `part_file_name` must point to valid null-terminated UTF-8 C strings.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_delete_partial_transfer(
    dest_dir: *const c_char,
    part_file_name: *const c_char,
) -> *mut c_char {
    let result = catch_unwind(|| {
        let dest_dir_str = match parse_c_str(dest_dir) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };
        let part_name_str = match parse_c_str(part_file_name) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        match api::delete_partial_transfer(dest_dir_str.to_string(), part_name_str.to_string()) {
            Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
            Err(err) => to_json_c_string(&serde_json::json!({ "err": err })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Binds a loopback bridge endpoint on `127.0.0.1:0` with a 16-byte random token (§8.1).
///
/// Returns a JSON string: `{"ok": {"port": u16, "auth_token_hex": "..."}}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_loopback_bridge_bind() -> *mut c_char {
    let result = catch_unwind(|| {
        let rt = match api::get_runtime() {
            Ok(r) => r,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        let endpoint =
            match api::run_async(rt, crate::loopback_bridge::LoopbackBridgeEndpoint::bind()) {
                Ok(ep) => ep,
                Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
            };

        let (port, auth_token_hex) = endpoint.handshake_info();
        to_json_c_string(&serde_json::json!({
            "ok": {
                "port": port,
                "auth_token_hex": auth_token_hex,
            }
        }))
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Binds an existing socket descriptor to a designated Android `Network` handle (§8.2 & Appendix C.2).
///
/// Returns `0` on success, or `-1` on error.
///
/// # Safety
///
/// `socket_fd` must be a valid open socket descriptor.
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_bind_socket_to_network(network_handle: u64, socket_fd: i32) -> i32 {
    let result = catch_unwind(|| {
        match crate::android_bridge::bind_socket_to_android_network(network_handle, socket_fd) {
            Ok(()) => 0,
            Err(_) => -1,
        }
    });

    result.unwrap_or(-1)
}

/// Checks the network blocked reason for a socket (Android 17+ / API 37 §8.2).
///
/// Returns `0` if unblocked or unsupported, or `1` if blocked by local network permission.
///
/// # Safety
///
/// `socket_fd` must be a valid open socket descriptor.
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_check_network_blocked_reason(socket_fd: i32) -> u32 {
    let result =
        catch_unwind(|| crate::android_bridge::check_android_network_blocked_reason(socket_fd));

    result.unwrap_or(0)
}

/// Wraps a 32-byte secret key hex string with hardware-backed key protection (§5.1).
///
/// Returns a JSON string: `{"ok": "<wrapped_hex>"}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `raw_key_hex` must point to a valid null-terminated C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_wrap_identity_key(raw_key_hex: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let hex_str = match parse_c_str(raw_key_hex) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        match crate::keywrap_bridge::wrap_identity_key_hex(hex_str) {
            Ok(wrapped) => to_json_c_string(&serde_json::json!({ "ok": wrapped })),
            Err(e) => to_json_c_string(&serde_json::json!({ "err": e })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Unwraps an encrypted identity key hex string back into the raw 32-byte secret key hex (§5.1).
///
/// Returns a JSON string: `{"ok": "<raw_key_hex>"}` or `{"err": FfiCoreError}`.
///
/// # Safety
///
/// `wrapped_hex` must point to a valid null-terminated C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_unwrap_identity_key(wrapped_hex: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let hex_str = match parse_c_str(wrapped_hex) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };

        match crate::keywrap_bridge::unwrap_identity_key_hex(hex_str) {
            Ok(unwrapped) => to_json_c_string(&serde_json::json!({ "ok": unwrapped })),
            Err(e) => to_json_c_string(&serde_json::json!({ "err": e })),
        }
    });

    result.unwrap_or_else(|_| panic_error_json())
}

/// Registers external C-ABI keywrap callbacks from native platform code.
///
/// Passing null function pointers clears callbacks and restores software fallback.
/// Returns `0` on success, or `-1` on error.
///
/// # Safety
///
/// If provided, `wrap_fn` and `unwrap_fn` must be valid function pointers conforming to the
/// expected C-ABI calling convention and must not unwind across the boundary.
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_register_keywrap_callbacks(
    wrap_fn: Option<crate::keywrap_bridge::CKeyWrapFn>,
    unwrap_fn: Option<crate::keywrap_bridge::CKeyUnwrapFn>,
) -> i32 {
    let result = catch_unwind(|| match (wrap_fn, unwrap_fn) {
        (Some(w), Some(u)) => {
            crate::keywrap_bridge::register_c_keywrap_callbacks(w, u);
            0
        }
        _ => {
            crate::keywrap_bridge::clear_keywrap_callbacks();
            0
        }
    });

    result.unwrap_or(-1)
}

#[derive(serde::Deserialize)]
struct ProbePeerRequest {
    target_addrs: Vec<String>,
    #[serde(default = "default_probe_timeout_ms")]
    timeout_ms: u64,
}

#[derive(serde::Deserialize)]
struct TestLinkSpeedRequest {
    target_addrs: Vec<String>,
    #[serde(default = "default_link_test_duration_ms")]
    duration_ms: u64,
}

fn default_link_test_duration_ms() -> u64 {
    3000
}

fn default_probe_timeout_ms() -> u64 {
    3500
}

#[derive(serde::Deserialize)]
struct PairPeerRequest {
    target_addrs: Vec<String>,
    #[serde(default)]
    qr_uri: Option<String>,
}

/// Probes candidate `ip:port` addresses for reachability, RTT, and peer metadata.
///
/// # Safety
///
/// `req_json` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_probe_peer(req_json: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(req_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };
        let req: ProbePeerRequest = match serde_json::from_str(json_str) {
            Ok(r) => r,
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "INVALID_ARGS".into(),
                        message_key: "error.invalid_args".into(),
                        retryable: false, wire_code: None,
                        detail: Some(format!("Invalid ProbePeerRequest JSON: {e}")),
                    }
                }));
            }
        };
        match crate::api::probe_peer(req.target_addrs, req.timeout_ms) {
            Ok(info) => to_json_c_string(&serde_json::json!({ "ok": info })),
            Err(e) => to_json_c_string(&serde_json::json!({ "err": e })),
        }
    });
    result.unwrap_or_else(|_| panic_error_json())
}

/// Runs an authenticated, memory-only link speed test against candidate `ip:port` addresses (#41c / B10).
///
/// # Safety
///
/// `req_json` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_test_link_speed(req_json: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(req_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };
        let req: TestLinkSpeedRequest = match serde_json::from_str(json_str) {
            Ok(r) => r,
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "INVALID_ARGS".into(),
                        message_key: "error.invalid_args".into(),
                        retryable: false, wire_code: None,
                        detail: Some(format!("Invalid TestLinkSpeedRequest JSON: {e}")),
                    }
                }));
            }
        };
        match crate::api::test_link_speed(req.target_addrs, req.duration_ms) {
            Ok(info) => to_json_c_string(&serde_json::json!({ "ok": info })),
            Err(e) => to_json_c_string(&serde_json::json!({ "err": e })),
        }
    });
    result.unwrap_or_else(|_| panic_error_json())
}

/// Initiates a zero-file mutual SAS pairing session that promotes both peers to Trusted.
///
/// # Safety
///
/// `req_json` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_pair_peer(req_json: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(req_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };
        let req: PairPeerRequest = match serde_json::from_str(json_str) {
            Ok(r) => r,
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "INVALID_ARGS".into(),
                        message_key: "error.invalid_args".into(),
                        retryable: false, wire_code: None,
                        detail: Some(format!("Invalid PairPeerRequest JSON: {e}")),
                    }
                }));
            }
        };
        match crate::api::pair_peer(req.target_addrs, req.qr_uri) {
            Ok(session) => to_json_c_string(&serde_json::json!({ "ok": session })),
            Err(e) => to_json_c_string(&serde_json::json!({ "err": e })),
        }
    });
    result.unwrap_or_else(|_| panic_error_json())
}

#[derive(serde::Deserialize)]
struct AppendLogRequest {
    #[serde(default)]
    level: String,
    #[serde(default)]
    session: Option<u32>,
    message: String,
    #[serde(default)]
    detail: Option<String>,
}

/// Toggles global unredacted diagnostic logging (§9.5, #37).
///
/// # Safety
///
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_set_unredacted_logging(enabled: bool) -> *mut c_char {
    let result = catch_unwind(|| {
        crate::api::set_unredacted_logging_enabled(enabled);
        to_json_c_string(&serde_json::json!({ "ok": enabled }))
    });
    result.unwrap_or_else(|_| panic_error_json())
}

/// Appends a sanitized Flutter-side diagnostic line into the engine ring buffer & rolling `peerbolt.log` (#37).
///
/// # Safety
///
/// `req_json` must point to a valid null-terminated UTF-8 C string.
/// The returned pointer must be freed with [`pb_ffi_free_string`].
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_append_log(req_json: *const c_char) -> *mut c_char {
    let result = catch_unwind(|| {
        let json_str = match parse_c_str(req_json) {
            Ok(s) => s,
            Err(e) => return to_json_c_string(&serde_json::json!({ "err": e })),
        };
        let req: AppendLogRequest = match serde_json::from_str(json_str) {
            Ok(r) => r,
            Err(e) => {
                return to_json_c_string(&serde_json::json!({
                    "err": FfiCoreError {
                        code: "INVALID_ARGS".into(),
                        message_key: "error.invalid_args".into(),
                        retryable: false,
                        wire_code: None,
                        detail: Some(format!("Invalid AppendLogRequest JSON: {e}")),
                    }
                }));
            }
        };
        match crate::api::append_diagnostic_log(&req.level, req.session, req.message, req.detail) {
            Ok(()) => to_json_c_string(&serde_json::json!({ "ok": true })),
            Err(e) => to_json_c_string(&serde_json::json!({ "err": e })),
        }
    });
    result.unwrap_or_else(|_| panic_error_json())
}

/// Returns `true` when compiled with Cargo feature `disable-telemetry` (#39).
///
/// # Safety
///
/// Always safe to invoke.
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_is_telemetry_compiled_out() -> bool {
    crate::api::is_telemetry_compiled_out()
}

/// Sets the host thermal pressure level (`0=none, 1=light, 2=moderate, 3=severe/critical`) (#41e / A8).
///
/// # Safety
///
/// Always safe to invoke.
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_set_thermal_state(level: u8) {
    let _ = std::panic::catch_unwind(|| {
        crate::api::set_thermal_pressure_level(level);
    });
}

/// Verifies a domain-separated Ed25519 signature over an `updates.json` `payload_json` string.
///
/// # Safety
///
/// All pointers must either be null (returns `false`) or valid NUL-terminated UTF-8 C strings.
#[no_mangle]
pub unsafe extern "C" fn pb_ffi_verify_manifest_ed25519(
    pubkey_hex: *const c_char,
    payload_utf8: *const c_char,
    sig_b64: *const c_char,
) -> bool {
    if pubkey_hex.is_null() || payload_utf8.is_null() || sig_b64.is_null() {
        return false;
    }
    let res = std::panic::catch_unwind(|| {
        let Ok(pk) = unsafe { CStr::from_ptr(pubkey_hex) }.to_str() else {
            return false;
        };
        let Ok(payload) = unsafe { CStr::from_ptr(payload_utf8) }.to_str() else {
            return false;
        };
        let Ok(sig) = unsafe { CStr::from_ptr(sig_b64) }.to_str() else {
            return false;
        };
        crate::api::verify_manifest_ed25519(pk, payload, sig)
    });
    res.unwrap_or(false)
}
