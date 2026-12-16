// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;
use std::time::Duration;
use tempfile::tempdir;

use peerbolt_ffi::*;

fn create_test_files(dir: &Path) {
    std::fs::write(dir.join("small1.txt"), b"Hello from Peerbolt pb-ffi!").unwrap();

    let sub = dir.join("nested");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("small2.txt"), vec![0x42u8; 8192]).unwrap();

    // 8 MiB segmented file
    let large_file = sub.join("large_8mb.bin");
    let mut large_data = vec![0u8; 8 * 1024 * 1024];
    let mut state = 0x12345678_9abcdef0u64;
    for chunk in large_data.chunks_mut(8) {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let bytes = state.to_le_bytes();
        chunk.copy_from_slice(&bytes[..chunk.len()]);
    }
    std::fs::write(large_file, large_data).unwrap();
}

fn verify_received_files(src: &Path, dst: &Path) {
    let root_name = src.file_name().unwrap();
    let recv_root = dst.join(root_name);
    assert!(
        recv_root.exists(),
        "Received root directory missing: {:?}",
        recv_root
    );

    let s1 = recv_root.join("small1.txt");
    assert_eq!(std::fs::read(s1).unwrap(), b"Hello from Peerbolt pb-ffi!");

    let s2 = recv_root.join("nested").join("small2.txt");
    assert_eq!(std::fs::read(s2).unwrap(), vec![0x42u8; 8192]);

    let large = recv_root.join("nested").join("large_8mb.bin");
    let meta = std::fs::metadata(&large).unwrap();
    assert_eq!(meta.len(), 8 * 1024 * 1024);

    let original = std::fs::read(src.join("nested").join("large_8mb.bin")).unwrap();
    let received = std::fs::read(&large).unwrap();
    assert_eq!(original, received);
}

#[test]
fn test_full_end_to_end_transfer_driven_exclusively_via_pb_ffi() {
    let rt = get_runtime().expect("Tokio runtime must be initialized");
    let tx_temp = tempdir().expect("tx_temp");
    let rx_temp = tempdir().expect("rx_temp");

    create_test_files(tx_temp.path());

    // 1. Initialize receiver engine instance via FFI
    let rx_config = FfiEngineConfig {
        require_wrapped_identity: false,
        listen_port: 0,
        device_name: "FFI Receiver".into(),
        device_class: "desktop".into(),
        download_dir: rx_temp.path().to_string_lossy().to_string(),
        temp_dir: rx_temp.path().join("tmp").to_string_lossy().to_string(),
        visibility: FfiVisibilityMode::Everyone,
        default_collision_policy: peerbolt_ffi::types::FfiCollisionPolicy::AutoRename,
        identity_key_hex: None,
        local_os_version: None,
    };
    let receiver = FfiEngine::new(rt, rx_config).expect("Receiver FfiEngine must initialize");

    // 2. Generate pairing QR URI from receiver
    let qr_uri = receiver
        .generate_qr_uri(
            "test-net".into(),
            "secret123".into(),
            "sae".into(),
            "127.0.0.1".into(),
            300,
        )
        .expect("generate_qr_uri must succeed");

    // Verify QR URI parses properly through FFI
    let qr_info = parse_qr_uri(qr_uri.clone()).expect("parse_qr_uri must succeed");
    assert_eq!(qr_info.version, 1);
    assert_eq!(qr_info.ip, "127.0.0.1");

    // 3. Initialize sender engine instance via FFI
    let tx_config = FfiEngineConfig {
        require_wrapped_identity: false,
        listen_port: 0,
        device_name: "FFI Sender".into(),
        device_class: "desktop".into(),
        download_dir: tx_temp.path().to_string_lossy().to_string(),
        temp_dir: tx_temp.path().join("tmp").to_string_lossy().to_string(),
        visibility: FfiVisibilityMode::Everyone,
        default_collision_policy: peerbolt_ffi::types::FfiCollisionPolicy::AutoRename,
        identity_key_hex: None,
        local_os_version: None,
    };
    let sender = FfiEngine::new(rt, tx_config).expect("Sender FfiEngine must initialize");

    // 4. Initiate transfer using QR URI
    let session_handle = sender
        .send_to_peer(
            vec![],
            vec![tx_temp.path().to_string_lossy().to_string()],
            Some(qr_uri),
        )
        .expect("send_to_peer must succeed");
    assert!(session_handle > 0);

    // 5. Drive session to completion by polling FFI events and telemetry
    let start = std::time::Instant::now();
    let mut rx_completed = false;
    let mut tx_completed = false;
    let mut saw_progress = false;

    while start.elapsed() < Duration::from_secs(20) {
        // Poll receiver events
        while let Some(evt) = receiver.poll_next_event() {
            match evt {
                FfiEngineEvent::IncomingOffer { session, .. } => {
                    receiver
                        .accept_offer(session, None, FfiCollisionPolicy::AutoRename)
                        .expect("accept_offer must succeed");
                }
                FfiEngineEvent::SessionCompleted { .. } => {
                    rx_completed = true;
                }
                FfiEngineEvent::Error(err) => {
                    panic!("Receiver encountered unexpected FfiCoreError: {:?}", err);
                }
                _ => {}
            }
        }

        // Poll sender events
        while let Some(evt) = sender.poll_next_event() {
            match evt {
                FfiEngineEvent::SessionCompleted { .. } => {
                    tx_completed = true;
                }
                FfiEngineEvent::Error(err) => {
                    panic!("Sender encountered unexpected FfiCoreError: {:?}", err);
                }
                _ => {}
            }
        }

        // Poll progress telemetry ticks
        if let Some(tick) = receiver.latest_progress_tick() {
            saw_progress = true;
            assert!(tick.session > 0);
        }

        if rx_completed && tx_completed {
            break;
        }

        std::thread::sleep(Duration::from_millis(50));
    }

    assert!(rx_completed, "Receiver did not finish SessionCompleted");
    assert!(tx_completed, "Sender did not finish SessionCompleted");
    assert!(saw_progress, "Receiver did not report progress ticks");

    // 6. Verify full integrity of transferred files on disk
    verify_received_files(tx_temp.path(), rx_temp.path());

    receiver.dispose().expect("receiver dispose must succeed");
    sender.dispose().expect("sender dispose must succeed");
}
