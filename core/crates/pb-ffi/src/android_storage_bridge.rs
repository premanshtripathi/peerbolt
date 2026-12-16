// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Zero-UI-hop Android JNI bridge for `pb_storage::ScopedStorageBackend` (Phase 8 Step B3).
//!
//! Invoked directly from Tokio `spawn_blocking` worker threads using daemon JNI attachment
//! and bounded local reference frames so multi-GB transfers and batched small-file packs
//! stream straight through kernel `pwrite`/`pread` on detached `ParcelFileDescriptor`s
//! without touching the Android UI thread.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, UNIX_EPOCH};

use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::jlong;
use jni::{JNIEnv, JavaVM};
use pb_storage::scoped::{
    register_scoped_storage_backend, ScopedOpenedSink, ScopedPartialEntry, ScopedStorageBackend,
};
use pb_storage::sink::FileMetadataLite;
use pb_storage::StorageError;
use serde::Deserialize;

static ANDROID_STORAGE_BRIDGE: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

#[derive(Deserialize)]
struct JniFileMetadata {
    is_file: bool,
    len: u64,
    mtime_ms: Option<i64>,
}

#[derive(Deserialize)]
struct JniOpenedSink {
    fd: Option<i32>,
    token: Option<String>,
    err: Option<String>,
}

#[derive(Deserialize)]
struct JniPartialEntry {
    file_name: String,
    bytes_on_disk: u64,
    modified_unix_secs: u64,
}

/// Registers the Kotlin `AndroidStorageBridge` singleton with `pb-storage`.
///
/// # Safety
/// Called exclusively by the ART JVM via `System.loadLibrary("peerbolt_ffi")`.
#[no_mangle]
pub extern "system" fn Java_in_premansh_peerbolt_AndroidStorageBridge_nativeRegisterBridge(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
    bridge: JObject<'_>,
) {
    let Ok(vm) = env.get_java_vm() else {
        return;
    };
    let Ok(global_ref) = env.new_global_ref(bridge) else {
        return;
    };
    let _ = ANDROID_STORAGE_BRIDGE.set((vm, global_ref));
    register_scoped_storage_backend(Arc::new(AndroidJniScopedBackend));
}

struct AndroidJniScopedBackend;

impl AndroidJniScopedBackend {
    fn with_env<T, F>(&self, op: F) -> Result<T, StorageError>
    where
        F: FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<T, String>,
    {
        let (vm, bridge_ref) = ANDROID_STORAGE_BRIDGE.get().ok_or_else(|| {
            StorageError::Io(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "AndroidStorageBridge is not initialized",
            ))
        })?;
        let mut env = vm.attach_current_thread_as_daemon().map_err(|e| {
            StorageError::Io(std::io::Error::other(format!("JNI attach failed: {e}")))
        })?;
        let outcome =
            env.with_local_frame(24, |env| -> Result<Result<T, String>, jni::errors::Error> {
                match op(env, bridge_ref.as_obj()) {
                    Ok(v) => Ok(Ok(v)),
                    Err(msg) => {
                        if env.exception_check().unwrap_or(false) {
                            let _ = env.exception_clear();
                        }
                        Ok(Err(msg))
                    }
                }
            });
        match outcome {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(msg)) => Err(StorageError::Io(std::io::Error::other(format!(
                "AndroidStorageBridge error: {msg}"
            )))),
            Err(e) => Err(StorageError::Io(std::io::Error::other(format!(
                "AndroidStorageBridge JNI error: {e}"
            )))),
        }
    }

    fn read_optional_jstring(
        env: &mut JNIEnv<'_>,
        obj: JObject<'_>,
    ) -> Result<Option<String>, String> {
        if obj.is_null() {
            return Ok(None);
        }
        let jstr = JString::from(obj);
        let s: String = env
            .get_string(&jstr)
            .map_err(|e| format!("get_string failed: {e}"))?
            .into();
        Ok(Some(s))
    }
}

impl ScopedStorageBackend for AndroidJniScopedBackend {
    fn free_space(&self, root_uri: &str) -> Result<u64, StorageError> {
        self.with_env(|env, bridge| {
            let j_root = env.new_string(root_uri).map_err(|e| e.to_string())?;
            let val = env
                .call_method(
                    bridge,
                    "freeSpace",
                    "(Ljava/lang/String;)J",
                    &[JValue::Object(&j_root)],
                )
                .map_err(|e| e.to_string())?
                .j()
                .map_err(|e| e.to_string())?;
            if val < 0 {
                return Err("StatFs freeSpace unavailable".to_string());
            }
            Ok(val as u64)
        })
    }

    fn total_space(&self, root_uri: &str) -> Result<u64, StorageError> {
        self.with_env(|env, bridge| {
            let j_root = env.new_string(root_uri).map_err(|e| e.to_string())?;
            let val = env
                .call_method(
                    bridge,
                    "totalSpace",
                    "(Ljava/lang/String;)J",
                    &[JValue::Object(&j_root)],
                )
                .map_err(|e| e.to_string())?
                .j()
                .map_err(|e| e.to_string())?;
            if val < 0 {
                return Err("StatFs totalSpace unavailable".to_string());
            }
            Ok(val as u64)
        })
    }

    fn ensure_dir(&self, root_uri: &str, rel_dir: &str) -> Result<(), StorageError> {
        self.with_env(|env, bridge| {
            let j_root = env.new_string(root_uri).map_err(|e| e.to_string())?;
            let j_rel = env.new_string(rel_dir).map_err(|e| e.to_string())?;
            let ok = env
                .call_method(
                    bridge,
                    "ensureDir",
                    "(Ljava/lang/String;Ljava/lang/String;)Z",
                    &[JValue::Object(&j_root), JValue::Object(&j_rel)],
                )
                .map_err(|e| e.to_string())?
                .z()
                .map_err(|e| e.to_string())?;
            if ok {
                Ok(())
            } else {
                Err(format!("ensureDir failed for {rel_dir}"))
            }
        })
    }

    fn file_metadata(
        &self,
        root_uri: &str,
        rel_path: &str,
    ) -> Result<Option<FileMetadataLite>, StorageError> {
        self.with_env(|env, bridge| {
            let j_root = env.new_string(root_uri).map_err(|e| e.to_string())?;
            let j_rel = env.new_string(rel_path).map_err(|e| e.to_string())?;
            let obj = env
                .call_method(
                    bridge,
                    "fileMetadata",
                    "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(&j_root), JValue::Object(&j_rel)],
                )
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            let Some(json_str) = Self::read_optional_jstring(env, obj)? else {
                return Ok(None);
            };
            let parsed: JniFileMetadata =
                serde_json::from_str(&json_str).map_err(|e| e.to_string())?;
            let modified = parsed
                .mtime_ms
                .filter(|&ms| ms >= 0)
                .map(|ms| UNIX_EPOCH + Duration::from_millis(ms as u64));
            Ok(Some(FileMetadataLite {
                is_file: parsed.is_file,
                len: parsed.len,
                modified,
            }))
        })
    }

    fn open_existing_part_fd(
        &self,
        root_uri: &str,
        rel_part_path: &str,
    ) -> Result<Option<i32>, StorageError> {
        self.with_env(|env, bridge| {
            let j_root = env.new_string(root_uri).map_err(|e| e.to_string())?;
            let j_rel = env.new_string(rel_part_path).map_err(|e| e.to_string())?;
            let fd = env
                .call_method(
                    bridge,
                    "openExistingPartFd",
                    "(Ljava/lang/String;Ljava/lang/String;)I",
                    &[JValue::Object(&j_root), JValue::Object(&j_rel)],
                )
                .map_err(|e| e.to_string())?
                .i()
                .map_err(|e| e.to_string())?;
            if fd < 0 {
                Ok(None)
            } else {
                Ok(Some(fd))
            }
        })
    }

    fn open_sink_fd(
        &self,
        root_uri: &str,
        rel_path: &str,
        size: u64,
        resume: bool,
    ) -> Result<ScopedOpenedSink, StorageError> {
        self.with_env(|env, bridge| {
            let j_root = env.new_string(root_uri).map_err(|e| e.to_string())?;
            let j_rel = env.new_string(rel_path).map_err(|e| e.to_string())?;
            let obj = env
                .call_method(
                    bridge,
                    "openSinkFd",
                    "(Ljava/lang/String;Ljava/lang/String;JZ)Ljava/lang/String;",
                    &[
                        JValue::Object(&j_root),
                        JValue::Object(&j_rel),
                        JValue::Long(size as jlong),
                        JValue::Bool(u8::from(resume)),
                    ],
                )
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            let Some(json_str) = Self::read_optional_jstring(env, obj)? else {
                return Err("openSinkFd returned null".to_string());
            };
            let parsed: JniOpenedSink =
                serde_json::from_str(&json_str).map_err(|e| e.to_string())?;
            if let Some(err) = parsed.err {
                return Err(err);
            }
            let fd = parsed.fd.ok_or_else(|| "missing fd".to_string())?;
            let token = parsed.token.ok_or_else(|| "missing token".to_string())?;
            Ok(ScopedOpenedSink { fd, token })
        })
    }

    fn finalize_sink(&self, token: &str, mtime_ns: Option<i64>) -> Result<String, StorageError> {
        self.with_env(|env, bridge| {
            let j_tok = env.new_string(token).map_err(|e| e.to_string())?;
            let mtime_arg = mtime_ns.unwrap_or(i64::MIN);
            let obj = env
                .call_method(
                    bridge,
                    "finalizeSink",
                    "(Ljava/lang/String;J)Ljava/lang/String;",
                    &[JValue::Object(&j_tok), JValue::Long(mtime_arg)],
                )
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            let Some(final_uri) = Self::read_optional_jstring(env, obj)? else {
                return Err("finalizeSink returned null".to_string());
            };
            if final_uri.is_empty() {
                return Err("finalizeSink failed".to_string());
            }
            Ok(final_uri)
        })
    }

    fn abort_sink(&self, token: &str, keep_partial: bool) -> Result<(), StorageError> {
        self.with_env(|env, bridge| {
            let j_tok = env.new_string(token).map_err(|e| e.to_string())?;
            let _ = env
                .call_method(
                    bridge,
                    "abortSink",
                    "(Ljava/lang/String;Z)Z",
                    &[JValue::Object(&j_tok), JValue::Bool(u8::from(keep_partial))],
                )
                .map_err(|e| e.to_string())?
                .z()
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    fn list_partials(&self, root_uri: &str) -> Result<Vec<ScopedPartialEntry>, StorageError> {
        self.with_env(|env, bridge| {
            let j_root = env.new_string(root_uri).map_err(|e| e.to_string())?;
            let obj = env
                .call_method(
                    bridge,
                    "listPartialsJson",
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(&j_root)],
                )
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            let Some(json_str) = Self::read_optional_jstring(env, obj)? else {
                return Ok(Vec::new());
            };
            let parsed: Vec<JniPartialEntry> =
                serde_json::from_str(&json_str).map_err(|e| e.to_string())?;
            Ok(parsed
                .into_iter()
                .map(|p| ScopedPartialEntry {
                    file_name: p.file_name,
                    bytes_on_disk: p.bytes_on_disk,
                    modified_unix_secs: p.modified_unix_secs,
                })
                .collect())
        })
    }

    fn delete_partial(&self, root_uri: &str, part_name: &str) -> Result<(), StorageError> {
        self.with_env(|env, bridge| {
            let j_root = env.new_string(root_uri).map_err(|e| e.to_string())?;
            let j_part = env.new_string(part_name).map_err(|e| e.to_string())?;
            let ok = env
                .call_method(
                    bridge,
                    "deletePartial",
                    "(Ljava/lang/String;Ljava/lang/String;)Z",
                    &[JValue::Object(&j_root), JValue::Object(&j_part)],
                )
                .map_err(|e| e.to_string())?
                .z()
                .map_err(|e| e.to_string())?;
            if ok {
                Ok(())
            } else {
                Err(format!("deletePartial failed for {part_name}"))
            }
        })
    }
}
