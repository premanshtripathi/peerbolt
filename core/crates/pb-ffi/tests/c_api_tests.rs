// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for C-ABI FFI entrypoints in `core/crates/pb-ffi/src/c_api.rs`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use tempfile::tempdir;

use peerbolt_ffi::c_api::*;

unsafe fn c_to_string(ptr: *mut c_char) -> String {
    assert!(!ptr.is_null(), "Expected non-null C string pointer");
    let s = CStr::from_ptr(ptr)
        .to_str()
        .expect("valid UTF-8")
        .to_string();
    pb_ffi_free_string(ptr);
    s
}

#[test]
fn test_c_api_lifecycle_and_features() {
    let temp_dir = tempdir().expect("tempdir failed");
    let download_dir = temp_dir.path().to_string_lossy().to_string();

    // 1. Initialize engine via C-ABI
    let config_val = serde_json::json!({
        "listen_port": 0,
        "device_name": "C-ABI Test Node",
        "device_class": 0,
        "download_dir": download_dir,
        "visibility": "Everyone"
    });
    let config_cstr = CString::new(config_val.to_string()).unwrap();

    let init_ptr = unsafe { pb_ffi_engine_init(config_cstr.as_ptr()) };
    let init_res_str = unsafe { c_to_string(init_ptr) };
    let init_json: serde_json::Value = serde_json::from_str(&init_res_str).unwrap();
    let peer_id = init_json["ok"]
        .as_str()
        .expect("init should return ok peer_id");
    assert!(!peer_id.is_empty(), "Peer ID should not be empty");

    // 2. Query local port
    let port = unsafe { pb_ffi_engine_local_port() };
    assert!(port > 0, "Local port should be positive, got {port}");

    // 3. Scan interfaces
    let scan_ptr = unsafe { pb_ffi_scan_interfaces() };
    let scan_str = unsafe { c_to_string(scan_ptr) };
    let scan_json: serde_json::Value = serde_json::from_str(&scan_str).unwrap();
    assert!(
        scan_json["ok"].is_array(),
        "scan_interfaces should return ok array"
    );

    // 4. Update visibility
    let vis_ptr = unsafe { pb_ffi_set_visibility(1, 120) };
    let vis_str = unsafe { c_to_string(vis_ptr) };
    let vis_json: serde_json::Value = serde_json::from_str(&vis_str).unwrap();
    assert_eq!(vis_json["ok"], true);

    // 5. Generate and parse QR pairing URI
    let qr_req = serde_json::json!({
        "ssid": "PB_Direct_Net",
        "psk": "secret_key_123",
        "sec": "wpa2",
        "ip": "192.168.49.1",
        "ttl_secs": 300
    });
    let qr_req_cstr = CString::new(qr_req.to_string()).unwrap();
    let qr_gen_ptr = unsafe { pb_ffi_generate_qr_uri(qr_req_cstr.as_ptr()) };
    let qr_gen_str = unsafe { c_to_string(qr_gen_ptr) };
    let qr_gen_json: serde_json::Value = serde_json::from_str(&qr_gen_str).unwrap();
    let uri = qr_gen_json["ok"]
        .as_str()
        .expect("generate_qr_uri should return ok uri");
    assert!(
        uri.starts_with("peerbolt://j?"),
        "URI must begin with peerbolt://j?, got {uri}"
    );

    // Parse the generated QR URI
    let uri_cstr = CString::new(uri).unwrap();
    let qr_parse_ptr = unsafe { pb_ffi_parse_qr_uri(uri_cstr.as_ptr()) };
    let qr_parse_str = unsafe { c_to_string(qr_parse_ptr) };
    let qr_parse_json: serde_json::Value = serde_json::from_str(&qr_parse_str).unwrap();
    assert_eq!(qr_parse_json["ok"]["ssid"], "PB_Direct_Net");
    assert_eq!(qr_parse_json["ok"]["ip"], "192.168.49.1");

    // 6. Diagnostics
    let diag_ptr = unsafe { pb_ffi_get_diagnostics() };
    let diag_str = unsafe { c_to_string(diag_ptr) };
    let diag_json: serde_json::Value = serde_json::from_str(&diag_str).unwrap();
    assert!(
        diag_json.get("ok").is_some(),
        "Diagnostics export should succeed"
    );

    // 7. Loopback bridge bind test (§8.1)
    let loopback_ptr = unsafe { pb_ffi_loopback_bridge_bind() };
    let loopback_str = unsafe { c_to_string(loopback_ptr) };
    let loopback_json: serde_json::Value = serde_json::from_str(&loopback_str).unwrap();
    assert!(
        loopback_json.get("ok").is_some(),
        "loopback_bridge_bind should succeed"
    );
    let lb_port = loopback_json["ok"]["port"].as_u64().expect("valid port");
    let lb_token_hex = loopback_json["ok"]["auth_token_hex"]
        .as_str()
        .expect("valid auth token");
    assert!(lb_port > 0);
    assert_eq!(lb_token_hex.len(), 32);

    // 8. Trusted peers: list, set trust, verify, and forget
    let list_ptr = unsafe { pb_ffi_list_trusted_peers() };
    let list_str = unsafe { c_to_string(list_ptr) };
    let list_json: serde_json::Value = serde_json::from_str(&list_str).unwrap();
    assert!(list_json["ok"].is_array());

    let peer_hex = "0123456789abcdef0123456789abcdef";
    let peer_cstr = CString::new(peer_hex).unwrap();
    let set_ptr = unsafe { pb_ffi_set_peer_trust(peer_cstr.as_ptr(), 2) };
    let set_str = unsafe { c_to_string(set_ptr) };
    let set_json: serde_json::Value = serde_json::from_str(&set_str).unwrap();
    assert_eq!(set_json["ok"], true);

    let list2_ptr = unsafe { pb_ffi_list_trusted_peers() };
    let list2_str = unsafe { c_to_string(list2_ptr) };
    let list2_json: serde_json::Value = serde_json::from_str(&list2_str).unwrap();
    let peers_arr = list2_json["ok"].as_array().unwrap();
    assert!(peers_arr
        .iter()
        .any(|p| p["peer_id_hex"] == peer_hex && p["trust_level"] == "Trusted"));

    // 8b. Granular peer policy update + clipboard_pending C-ABI checks
    let policy_req = serde_json::json!({
        "peer_id": peer_hex,
        "auto_accept_files": false,
        "auto_accept_clipboard": true,
        "auto_copy_clipboard": true,
        "max_session_bytes": 104857600u64,
    })
    .to_string();
    let policy_cstr = CString::new(policy_req).unwrap();
    let pol_ptr = unsafe { pb_ffi_set_peer_policy(policy_cstr.as_ptr()) };
    let pol_str = unsafe { c_to_string(pol_ptr) };
    let pol_json: serde_json::Value = serde_json::from_str(&pol_str).unwrap();
    assert_eq!(pol_json["ok"], true);

    let list3_ptr = unsafe { pb_ffi_list_trusted_peers() };
    let list3_str = unsafe { c_to_string(list3_ptr) };
    let list3_json: serde_json::Value = serde_json::from_str(&list3_str).unwrap();
    let updated_peer = list3_json["ok"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["peer_id_hex"] == peer_hex)
        .unwrap();
    assert_eq!(updated_peer["auto_accept_files"], false);
    assert_eq!(updated_peer["auto_accept_clipboard"], true);
    assert_eq!(updated_peer["auto_copy_clipboard"], true);
    assert_eq!(updated_peer["max_session_bytes"], 104857600u64);

    let cdir_ptr = unsafe { pb_ffi_clipboard_pending_dir() };
    let cdir_str = unsafe { c_to_string(cdir_ptr) };
    let cdir_json: serde_json::Value = serde_json::from_str(&cdir_str).unwrap();
    assert!(cdir_json["ok"]
        .as_str()
        .unwrap()
        .ends_with("clipboard_pending"));

    let sweep_ptr = unsafe { pb_ffi_sweep_clipboard_pending(900) };
    let sweep_str = unsafe { c_to_string(sweep_ptr) };
    let sweep_json: serde_json::Value = serde_json::from_str(&sweep_str).unwrap();
    assert!(sweep_json["ok"].is_u64());

    let forget_ptr = unsafe { pb_ffi_forget_peer(peer_cstr.as_ptr()) };
    let forget_str = unsafe { c_to_string(forget_ptr) };
    let forget_json: serde_json::Value = serde_json::from_str(&forget_str).unwrap();
    assert_eq!(forget_json["ok"], true);

    // 9. Partial transfers: list, mock .part file, and delete
    let dir_cstr = CString::new(download_dir.clone()).unwrap();
    let part_list_ptr = unsafe { pb_ffi_list_partial_transfers(dir_cstr.as_ptr()) };
    let part_list_str = unsafe { c_to_string(part_list_ptr) };
    let part_list_json: serde_json::Value = serde_json::from_str(&part_list_str).unwrap();
    assert_eq!(part_list_json["ok"].as_array().unwrap().len(), 0);

    let mock_part = temp_dir.path().join("test_file.iso.pbpart");
    std::fs::write(&mock_part, vec![0u8; 1024]).unwrap();

    let part_list2_ptr = unsafe { pb_ffi_list_partial_transfers(dir_cstr.as_ptr()) };
    let part_list2_str = unsafe { c_to_string(part_list2_ptr) };
    let part_list2_json: serde_json::Value = serde_json::from_str(&part_list2_str).unwrap();
    let partials = part_list2_json["ok"].as_array().unwrap();
    assert_eq!(partials.len(), 1);
    assert_eq!(partials[0]["file_name"], "test_file.iso");

    let part_name_cstr = CString::new("test_file.iso.pbpart").unwrap();
    let del_ptr =
        unsafe { pb_ffi_delete_partial_transfer(dir_cstr.as_ptr(), part_name_cstr.as_ptr()) };
    let del_str = unsafe { c_to_string(del_ptr) };
    let del_json: serde_json::Value = serde_json::from_str(&del_str).unwrap();
    assert_eq!(del_json["ok"], true);
    assert!(!mock_part.exists());

    // 10. Poll event and tick (should not crash, returns null or valid JSON)
    let evt_ptr = unsafe { pb_ffi_poll_next_event() };
    if !evt_ptr.is_null() {
        let _ = unsafe { c_to_string(evt_ptr) };
    }

    let tick_ptr = unsafe { pb_ffi_latest_progress_tick() };
    if !tick_ptr.is_null() {
        let _ = unsafe { c_to_string(tick_ptr) };
    }

    // 11. Gracefully dispose engine
    let disp_ptr = unsafe { pb_ffi_engine_dispose() };
    let disp_str = unsafe { c_to_string(disp_ptr) };
    let disp_json: serde_json::Value = serde_json::from_str(&disp_str).unwrap();
    assert_eq!(disp_json["ok"], true);

    // After dispose, local port returns -1
    let port_after = unsafe { pb_ffi_engine_local_port() };
    assert_eq!(port_after, -1);
}

#[test]
fn test_c_api_error_and_null_safety() {
    // 1. pb_ffi_free_string with null pointer is a safe no-op
    unsafe {
        pb_ffi_free_string(std::ptr::null_mut());
    }

    // 2. pb_ffi_engine_init with null pointer returns JSON error, does not panic or crash
    let err_ptr = unsafe { pb_ffi_engine_init(std::ptr::null()) };
    let err_str = unsafe { c_to_string(err_ptr) };
    let err_json: serde_json::Value = serde_json::from_str(&err_str).unwrap();
    assert_eq!(err_json["err"]["code"], "NULL_POINTER");

    // 3. pb_ffi_engine_init with invalid JSON returns JSON error
    let bad_json_cstr = CString::new("{ invalid json").unwrap();
    let bad_ptr = unsafe { pb_ffi_engine_init(bad_json_cstr.as_ptr()) };
    let bad_str = unsafe { c_to_string(bad_ptr) };
    let bad_json: serde_json::Value = serde_json::from_str(&bad_str).unwrap();
    assert_eq!(bad_json["err"]["code"], "CONFIG_PARSE_FAILED");

    // 4. Invalid visibility code returns JSON error
    let bad_vis_ptr = unsafe { pb_ffi_set_visibility(99, 0) };
    let bad_vis_str = unsafe { c_to_string(bad_vis_ptr) };
    let bad_vis_json: serde_json::Value = serde_json::from_str(&bad_vis_str).unwrap();
    assert_eq!(bad_vis_json["err"]["code"], "INVALID_VISIBILITY_MODE");

    // 5. Network binding and blocked reason C-ABI
    let bind_ok = unsafe { pb_ffi_bind_socket_to_network(99999, 15) };
    assert_eq!(bind_ok, 0);

    let bind_bad_fd = unsafe { pb_ffi_bind_socket_to_network(99999, -1) };
    assert_eq!(bind_bad_fd, -1);

    let bind_bad_net = unsafe { pb_ffi_bind_socket_to_network(0, 15) };
    assert_eq!(bind_bad_net, -1);

    let blocked_reason = unsafe { pb_ffi_check_network_blocked_reason(15) };
    assert_eq!(blocked_reason, 0);

    // 6. KeyWrap C-ABI roundtrip
    let raw_key = "11223344556677889900aabbccddeeff11223344556677889900aabbccddeeff";
    let raw_cstr = CString::new(raw_key).unwrap();

    let wrap_ptr = unsafe { pb_ffi_wrap_identity_key(raw_cstr.as_ptr()) };
    let wrap_str = unsafe { c_to_string(wrap_ptr) };
    let wrap_json: serde_json::Value = serde_json::from_str(&wrap_str).unwrap();
    let wrapped_hex = wrap_json["ok"].as_str().expect("wrap should succeed");
    assert_ne!(wrapped_hex, raw_key);

    let wrapped_cstr = CString::new(wrapped_hex).unwrap();
    let unwrap_ptr = unsafe { pb_ffi_unwrap_identity_key(wrapped_cstr.as_ptr()) };
    let unwrap_str = unsafe { c_to_string(unwrap_ptr) };
    let unwrap_json: serde_json::Value = serde_json::from_str(&unwrap_str).unwrap();
    let unwrapped_hex = unwrap_json["ok"].as_str().expect("unwrap should succeed");
    assert_eq!(unwrapped_hex, raw_key);

    // Test KeyWrap error on null pointer
    let null_wrap_ptr = unsafe { pb_ffi_wrap_identity_key(std::ptr::null()) };
    let null_wrap_str = unsafe { c_to_string(null_wrap_ptr) };
    let null_wrap_json: serde_json::Value = serde_json::from_str(&null_wrap_str).unwrap();
    assert_eq!(null_wrap_json["err"]["code"], "NULL_POINTER");

    // Clear callbacks via C-ABI
    let reg_res = unsafe { pb_ffi_register_keywrap_callbacks(None, None) };
    assert_eq!(reg_res, 0);
}

#[test]
fn test_c_api_verify_manifest_ed25519() {
    use std::ffi::CString;

    let seed = pb_crypto::generate_manifest_signing_seed().expect("seed");
    let pk = pb_crypto::manifest_public_key_from_seed(&seed).expect("pk");
    let payload = r#"{"latest_version":"1.0.0"}"#;
    let sig = pb_crypto::sign_manifest_payload(&seed, payload.as_bytes()).expect("sig");

    let c_pk = CString::new(pb_crypto::encode_key_hex(&pk)).unwrap();
    let c_payload = CString::new(payload).unwrap();
    let c_sig = CString::new(pb_crypto::encode_signature_b64(&sig)).unwrap();
    let c_bad = CString::new(r#"{"latest_version":"9.9.9"}"#).unwrap();

    unsafe {
        assert!(peerbolt_ffi::pb_ffi_verify_manifest_ed25519(
            c_pk.as_ptr(),
            c_payload.as_ptr(),
            c_sig.as_ptr()
        ));
        assert!(!peerbolt_ffi::pb_ffi_verify_manifest_ed25519(
            c_pk.as_ptr(),
            c_bad.as_ptr(),
            c_sig.as_ptr()
        ));
        assert!(!peerbolt_ffi::pb_ffi_verify_manifest_ed25519(
            std::ptr::null(),
            c_payload.as_ptr(),
            c_sig.as_ptr()
        ));
    }
}
