// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! External Hardware KeyWrap Callback Bridge (§3.6 & §5.1).
//!
//! Provides a pluggable registry allowing native platforms (Android Keystore, iOS/macOS Keychain,
//! Windows DPAPI, Linux Secret Service) to register C-ABI or native Rust key-wrapping callbacks.
//! When running in CLI or headless test mode without registered native callbacks, automatically
//! falls back to [`pb_crypto::identity::InMemoryKeyWrap`].

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::Mutex;

use pb_crypto::error::CryptoError;
use pb_crypto::identity::{InMemoryKeyWrap, KeyWrap};
use zeroize::Zeroizing;

use crate::types::{from_hex, to_hex, FfiCoreError};

/// Native Rust callback type for wrapping a 32-byte secret into a ciphertext blob.
pub type KeyWrapCallback =
    Box<dyn Fn(&[u8; 32]) -> Result<Vec<u8>, FfiCoreError> + Send + Sync + 'static>;

/// Native Rust callback type for unwrapping a ciphertext blob back into a zeroizing 32-byte secret.
pub type KeyUnwrapCallback =
    Box<dyn Fn(&[u8]) -> Result<Zeroizing<[u8; 32]>, FfiCoreError> + Send + Sync + 'static>;

/// C-ABI callback function pointer for wrapping raw 32-byte key hex to wrapped hex string.
/// The returned pointer must point to a null-terminated C string allocated by the foreign code.
pub type CKeyWrapFn = unsafe extern "C" fn(raw_key_hex: *const c_char) -> *mut c_char;

/// C-ABI callback function pointer for unwrapping wrapped hex to 32-byte key hex string.
/// The returned pointer must point to a null-terminated C string allocated by the foreign code.
pub type CKeyUnwrapFn = unsafe extern "C" fn(wrapped_hex: *const c_char) -> *mut c_char;

struct KeyWrapRegistry {
    rust_wrap: Option<KeyWrapCallback>,
    rust_unwrap: Option<KeyUnwrapCallback>,
    c_wrap: Option<CKeyWrapFn>,
    c_unwrap: Option<CKeyUnwrapFn>,
    fallback: InMemoryKeyWrap,
}

static KEYWRAP_REGISTRY: Mutex<Option<KeyWrapRegistry>> = Mutex::new(None);

fn with_registry<F, R>(f: F) -> R
where
    F: FnOnce(&mut KeyWrapRegistry) -> R,
{
    let mut guard = KEYWRAP_REGISTRY.lock().unwrap();
    if guard.is_none() {
        *guard = Some(KeyWrapRegistry {
            rust_wrap: None,
            rust_unwrap: None,
            c_wrap: None,
            c_unwrap: None,
            fallback: InMemoryKeyWrap::new(*b"PeerboltDefaultFallbackKey000000"),
        });
    }
    f(guard.as_mut().unwrap())
}

/// Registers native Rust callbacks for platform-specific hardware key wrapping.
pub fn register_keywrap_callbacks(wrap_fn: KeyWrapCallback, unwrap_fn: KeyUnwrapCallback) {
    with_registry(|reg| {
        reg.rust_wrap = Some(wrap_fn);
        reg.rust_unwrap = Some(unwrap_fn);
    });
}

/// Registers C-ABI function pointer callbacks for platform-specific hardware key wrapping.
pub fn register_c_keywrap_callbacks(wrap_fn: CKeyWrapFn, unwrap_fn: CKeyUnwrapFn) {
    with_registry(|reg| {
        reg.c_wrap = Some(wrap_fn);
        reg.c_unwrap = Some(unwrap_fn);
    });
}

/// Clears registered platform callbacks, reverting to default software fallback wrapping.
pub fn clear_keywrap_callbacks() {
    with_registry(|reg| {
        reg.rust_wrap = None;
        reg.rust_unwrap = None;
        reg.c_wrap = None;
        reg.c_unwrap = None;
    });
}

/// Wraps a 32-byte secret key using registered platform callbacks or the in-memory fallback.
pub fn wrap_identity_key_bytes(secret: &[u8; 32]) -> Result<Vec<u8>, FfiCoreError> {
    let (rust_cb, c_cb) = with_registry(|reg| (reg.rust_wrap.is_some(), reg.c_wrap));

    if rust_cb {
        return with_registry(|reg| {
            let cb = reg.rust_wrap.as_ref().unwrap();
            cb(secret)
        });
    }

    if let Some(c_fn) = c_cb {
        let raw_hex = to_hex(secret);
        let c_hex = CString::new(raw_hex).map_err(|e| FfiCoreError {
            code: "KEYWRAP_C_STRING_ERROR".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.keywrap.cstring".into(),
            detail: Some(e.to_string()),
        })?;

        let res_ptr = unsafe { c_fn(c_hex.as_ptr()) };
        if res_ptr.is_null() {
            return Err(FfiCoreError {
                code: "KEYWRAP_C_CALLBACK_FAILED".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.keywrap.c_failed".into(),
                detail: Some("C keywrap callback returned null".into()),
            });
        }

        let res_str = unsafe {
            let s = CStr::from_ptr(res_ptr).to_string_lossy().to_string();
            // Note: C-allocated string ownership depends on foreign implementation
            s
        };

        return from_hex(&res_str).map_err(|e| FfiCoreError {
            code: "KEYWRAP_INVALID_HEX".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.keywrap.hex".into(),
            detail: Some(format!("Invalid hex returned from C callback: {e}")),
        });
    }

    with_registry(|reg| {
        reg.fallback.wrap(secret).map_err(|e| FfiCoreError {
            code: "KEYWRAP_FALLBACK_FAILED".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.keywrap.fallback".into(),
            detail: Some(e.to_string()),
        })
    })
}

/// Unwraps an encrypted blob back into a zeroizing 32-byte secret key.
pub fn unwrap_identity_key_bytes(blob: &[u8]) -> Result<Zeroizing<[u8; 32]>, FfiCoreError> {
    let (rust_cb, c_cb) = with_registry(|reg| (reg.rust_unwrap.is_some(), reg.c_unwrap));

    if rust_cb {
        return with_registry(|reg| {
            let cb = reg.rust_unwrap.as_ref().unwrap();
            cb(blob)
        });
    }

    if let Some(c_fn) = c_cb {
        let wrapped_hex = to_hex(blob);
        let c_hex = CString::new(wrapped_hex).map_err(|e| FfiCoreError {
            code: "KEYWRAP_C_STRING_ERROR".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.keywrap.cstring".into(),
            detail: Some(e.to_string()),
        })?;

        let res_ptr = unsafe { c_fn(c_hex.as_ptr()) };
        if res_ptr.is_null() {
            return Err(FfiCoreError {
                code: "KEYWRAP_C_CALLBACK_FAILED".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.keywrap.c_failed".into(),
                detail: Some("C key unwrap callback returned null".into()),
            });
        }

        let res_str = unsafe { CStr::from_ptr(res_ptr).to_string_lossy().to_string() };

        let raw_bytes = from_hex(&res_str).map_err(|e| FfiCoreError {
            code: "KEYWRAP_INVALID_HEX".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.keywrap.hex".into(),
            detail: Some(format!("Invalid hex returned from C unwrap callback: {e}")),
        })?;

        if raw_bytes.len() != 32 {
            return Err(FfiCoreError {
                code: "KEYWRAP_INVALID_KEY_LENGTH".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.keywrap.length".into(),
                detail: Some(format!(
                    "Expected 32 bytes unwrapped key, got {}",
                    raw_bytes.len()
                )),
            });
        }

        let mut key = [0u8; 32];
        key.copy_from_slice(&raw_bytes);
        return Ok(Zeroizing::new(key));
    }

    with_registry(|reg| {
        reg.fallback.unwrap(blob).map_err(|e| FfiCoreError {
            code: "KEYWRAP_FALLBACK_FAILED".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.keywrap.fallback".into(),
            detail: Some(e.to_string()),
        })
    })
}

/// Wraps a 32-byte secret given as a 64-character hex string, returning wrapped bytes as hex.
pub fn wrap_identity_key_hex(raw_key_hex: &str) -> Result<String, FfiCoreError> {
    let raw_bytes = from_hex(raw_key_hex.trim()).map_err(|e| FfiCoreError {
        code: "INVALID_RAW_KEY_HEX".into(),
        wire_code: None,
        retryable: false,
        message_key: "error.keywrap.invalid_hex".into(),
        detail: Some(format!("Invalid hex: {e}")),
    })?;

    if raw_bytes.len() != 32 {
        return Err(FfiCoreError {
            code: "INVALID_KEY_LENGTH".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.keywrap.invalid_length".into(),
            detail: Some(format!(
                "Expected 32 bytes (64 hex chars), got {}",
                raw_bytes.len()
            )),
        });
    }

    let mut secret = [0u8; 32];
    secret.copy_from_slice(&raw_bytes);

    let wrapped = wrap_identity_key_bytes(&secret)?;
    Ok(to_hex(&wrapped))
}

/// Unwraps an encrypted blob hex string, returning the 32-byte secret as a 64-character hex string.
pub fn unwrap_identity_key_hex(wrapped_hex: &str) -> Result<String, FfiCoreError> {
    let blob = from_hex(wrapped_hex.trim()).map_err(|e| FfiCoreError {
        code: "INVALID_WRAPPED_HEX".into(),
        wire_code: None,
        retryable: false,
        message_key: "error.keywrap.invalid_hex".into(),
        detail: Some(format!("Invalid hex: {e}")),
    })?;

    let unwrapped = unwrap_identity_key_bytes(&blob)?;
    Ok(to_hex(&*unwrapped))
}

/// Platform key wrap adapter implementing [`pb_crypto::identity::KeyWrap`].
pub struct PlatformKeyWrap;

impl KeyWrap for PlatformKeyWrap {
    fn wrap(&self, secret: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        wrap_identity_key_bytes(secret)
            .map_err(|e| CryptoError::KeyWrap(e.detail.unwrap_or(e.code)))
    }

    fn unwrap(&self, blob: &[u8]) -> Result<Zeroizing<[u8; 32]>, CryptoError> {
        unwrap_identity_key_bytes(blob)
            .map_err(|e| CryptoError::KeyWrap(e.detail.unwrap_or(e.code)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn test_in_memory_fallback_keywrap_roundtrip() {
        let _lock = TEST_LOCK.lock().unwrap();
        clear_keywrap_callbacks();

        let raw_key = [0x42u8; 32];
        let raw_hex = to_hex(&raw_key);

        let wrapped_hex = wrap_identity_key_hex(&raw_hex).expect("wrap success");
        assert_ne!(wrapped_hex, raw_hex);

        let unwrapped_hex = unwrap_identity_key_hex(&wrapped_hex).expect("unwrap success");
        assert_eq!(unwrapped_hex, raw_hex);

        // Trait implementation test
        let platform_wrap = PlatformKeyWrap;
        let wrapped_bytes = platform_wrap.wrap(&raw_key).expect("platform wrap");
        let unwrapped_bytes = platform_wrap
            .unwrap(&wrapped_bytes)
            .expect("platform unwrap");
        assert_eq!(*unwrapped_bytes, raw_key);
    }

    #[test]
    fn test_custom_registered_callbacks() {
        let _lock = TEST_LOCK.lock().unwrap();
        clear_keywrap_callbacks();

        // Register mock custom XOR-with-0xAA callback
        register_keywrap_callbacks(
            Box::new(|secret| {
                let mut out = secret.to_vec();
                for b in &mut out {
                    *b ^= 0xAA;
                }
                Ok(out)
            }),
            Box::new(|blob| {
                if blob.len() != 32 {
                    return Err(FfiCoreError {
                        code: "LEN".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "k".into(),
                        detail: None,
                    });
                }
                let mut out = [0u8; 32];
                for i in 0..32 {
                    out[i] = blob[i] ^ 0xAA;
                }
                Ok(Zeroizing::new(out))
            }),
        );

        let raw_key = [0x01u8; 32];
        let raw_hex = to_hex(&raw_key);

        let wrapped_hex = wrap_identity_key_hex(&raw_hex).expect("custom wrap");
        let unwrapped_hex = unwrap_identity_key_hex(&wrapped_hex).expect("custom unwrap");
        assert_eq!(unwrapped_hex, raw_hex);

        clear_keywrap_callbacks();
    }

    #[test]
    fn test_invalid_key_hex_rejected() {
        let _lock = TEST_LOCK.lock().unwrap();
        clear_keywrap_callbacks();

        // Too short
        assert!(wrap_identity_key_hex("010203").is_err());
        // Invalid hex characters
        assert!(wrap_identity_key_hex(
            "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
        )
        .is_err());
    }
}
