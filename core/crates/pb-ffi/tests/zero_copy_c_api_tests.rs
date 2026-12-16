// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::{CStr, CString};

#[cfg_attr(not(unix), allow(unused_imports))]
use peerbolt_ffi::c_api::{pb_ffi_free_string, pb_ffi_send_memory_blob, pb_ffi_send_to_peer};

unsafe fn take_json(ptr: *mut std::os::raw::c_char) -> serde_json::Value {
    assert!(!ptr.is_null());
    let s = CStr::from_ptr(ptr).to_str().unwrap().to_owned();
    pb_ffi_free_string(ptr);
    serde_json::from_str(&s).unwrap()
}

#[test]
fn test_send_memory_blob_rejects_null_data_ptr_with_nonzero_len() {
    let meta =
        CString::new(r#"{"target_addrs":["127.0.0.1:41330"],"name":"note.pbnote.txt"}"#).unwrap();
    let val = unsafe { take_json(pb_ffi_send_memory_blob(meta.as_ptr(), std::ptr::null(), 16)) };
    assert_eq!(val["err"]["code"], "NULL_DATA_PTR");
}

#[cfg(unix)]
#[test]
fn test_send_to_peer_closes_detached_fd_on_error_without_leak() {
    use std::os::unix::io::IntoRawFd;

    let tmp = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(tmp.path(), b"fd-leak-check").unwrap();
    let raw_fd = std::fs::File::open(tmp.path()).unwrap().into_raw_fd();

    // Pair the valid detached FD with an invalid negative FD so pb_ffi_send_to_peer errors out.
    let req = CString::new(format!(
        r#"{{"target_addrs":["127.0.0.1:41330"],"fd_items":[{{"fd":{raw_fd},"name":"a.bin","size":13}},{{"fd":-1,"name":"bad.bin","size":1}}]}}"#
    ))
    .unwrap();
    let val = unsafe { take_json(pb_ffi_send_to_peer(req.as_ptr())) };
    assert_eq!(val["err"]["code"], "INVALID_RAW_FD");

    // On Linux, confirm the kernel closed raw_fd immediately when Rust dropped inputs.
    #[cfg(target_os = "linux")]
    assert!(
        !std::path::Path::new(&format!("/proc/self/fd/{raw_fd}")).exists(),
        "detached fd {raw_fd} leaked after C-ABI error"
    );
}
