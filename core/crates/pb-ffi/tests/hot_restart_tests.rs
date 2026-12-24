// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use peerbolt_ffi::*;
use tempfile::tempdir;

#[test]
fn test_idempotent_lifecycle_and_hot_restart_safety() {
    let temp_dir1 = tempdir().expect("tempdir 1");
    let temp_dir2 = tempdir().expect("tempdir 2");

    let config1 = FfiEngineConfig {
        require_wrapped_identity: false,
        listen_port: 0,
        device_name: "HotRestart Device 1".into(),
        device_class: "desktop".into(),
        download_dir: temp_dir1.path().to_string_lossy().to_string(),
        temp_dir: temp_dir1.path().join("tmp").to_string_lossy().to_string(),
        visibility: FfiVisibilityMode::Everyone,
        default_collision_policy: peerbolt_ffi::types::FfiCollisionPolicy::AutoRename,
        identity_key_hex: None,
        local_os_version: None,
    };

    // 1. Initial engine start
    let peer_id1 = engine_init(config1).expect("initial engine_init should succeed");
    assert!(!peer_id1.is_empty());
    let port1 = engine_local_port().expect("port1 should be active");
    assert!(port1 > 0);

    // 2. Hot-restart simulation: call engine_init again with new config without explicit dispose
    let config2 = FfiEngineConfig {
        require_wrapped_identity: false,
        listen_port: 0,
        device_name: "HotRestart Device 2".into(),
        device_class: "desktop".into(),
        download_dir: temp_dir2.path().to_string_lossy().to_string(),
        temp_dir: temp_dir2.path().join("tmp").to_string_lossy().to_string(),
        visibility: FfiVisibilityMode::Contacts,
        default_collision_policy: peerbolt_ffi::types::FfiCollisionPolicy::AutoRename,
        identity_key_hex: None,
        local_os_version: None,
    };

    let peer_id2 =
        engine_init(config2).expect("hot restart engine_init should succeed idempotently");
    assert!(!peer_id2.is_empty());
    let port2 = engine_local_port().expect("port2 should be active");
    assert!(port2 > 0);

    // 3. Graceful engine disposal
    engine_dispose().expect("engine_dispose should succeed");

    // 4. Verification that engine slot is cleared
    let post_dispose_port = engine_local_port();
    assert!(post_dispose_port.is_err());
    assert_eq!(
        post_dispose_port.unwrap_err().code,
        "ENGINE_NOT_INITIALIZED"
    );

    // 5. Idempotent dispose: subsequent call should succeed cleanly as no-op
    engine_dispose().expect("second engine_dispose should succeed idempotently");
}

#[test]
fn test_nested_partial_list_delete_and_journal_cleanup() {
    use peerbolt_ffi::api::FfiEngine;
    use peerbolt_ffi::types::{FfiCollisionPolicy, FfiEngineConfig, FfiVisibilityMode};

    let rt: &'static tokio::runtime::Runtime = Box::leak(Box::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    ));
    let base = std::env::temp_dir().join(format!("pb_ffi_partial_cleanup_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dest = base.join("dest");
    let state = base.join("state");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::create_dir_all(&state).unwrap();

    let engine = FfiEngine::new(
        rt,
        FfiEngineConfig {
            require_wrapped_identity: false,
            listen_port: 0,
            device_name: "Partial Cleanup Test".into(),
            device_class: "desktop".into(),
            download_dir: dest.to_string_lossy().to_string(),
            temp_dir: state.to_string_lossy().to_string(),
            visibility: FfiVisibilityMode::Everyone,
            default_collision_policy: FfiCollisionPolicy::AutoRename,
            identity_key_hex: None,
            local_os_version: None,
        },
    )
    .unwrap();

    let nested_dir = dest.join("folder").join("sub");
    std::fs::create_dir_all(&nested_dir).unwrap();
    let nested_part = nested_dir.join("movie.mp4.pbpart");
    std::fs::write(&nested_part, vec![0u8; 4096]).unwrap();
    let journal = dest.join(".peerbolt.journal");
    std::fs::write(&journal, b"dummy").unwrap();

    // 1. Recursive listing discovers nested .part file
    let listed = engine
        .list_partial_transfers(dest.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].file_name, "folder/sub/movie.mp4");
    assert_eq!(listed[0].part_path, nested_part.to_string_lossy());

    // 2. Traversal attempt is rejected
    assert!(engine
        .delete_partial_transfer(
            dest.to_string_lossy().to_string(),
            "../outside.pbpart".into(),
        )
        .is_err());

    // 3. Full part_path (as passed by Flutter UI) deletes nested .part + orphan journal
    engine
        .delete_partial_transfer(
            dest.to_string_lossy().to_string(),
            listed[0].part_path.clone(),
        )
        .unwrap();
    assert!(!nested_part.exists());
    assert!(!nested_dir.exists(), "empty nested subdir should be pruned");
    assert!(
        !dest.join("folder").exists(),
        "empty parent subdir should be pruned"
    );
    assert!(dest.exists(), "destination root must remain intact");
    assert!(!journal.exists());

    drop(engine);
    let _ = std::fs::remove_dir_all(&base);
}
