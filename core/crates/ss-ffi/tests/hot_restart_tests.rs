use ss_ffi::*;
use tempfile::tempdir;

#[test]
fn test_idempotent_lifecycle_and_hot_restart_safety() {
    let temp_dir1 = tempdir().expect("tempdir 1");
    let temp_dir2 = tempdir().expect("tempdir 2");

    let config1 = FfiEngineConfig {
        listen_port: 0,
        device_name: "HotRestart Device 1".into(),
        device_class: "desktop".into(),
        download_dir: temp_dir1.path().to_string_lossy().to_string(),
        temp_dir: temp_dir1.path().join("tmp").to_string_lossy().to_string(),
        visibility: FfiVisibilityMode::Everyone,
        default_collision_policy: ss_ffi::types::FfiCollisionPolicy::AutoRename,
        identity_key_hex: None,
    };

    // 1. Initial engine start
    let peer_id1 = engine_init(config1).expect("initial engine_init should succeed");
    assert!(!peer_id1.is_empty());
    let port1 = engine_local_port().expect("port1 should be active");
    assert!(port1 > 0);

    // 2. Hot-restart simulation: call engine_init again with new config without explicit dispose
    let config2 = FfiEngineConfig {
        listen_port: 0,
        device_name: "HotRestart Device 2".into(),
        device_class: "desktop".into(),
        download_dir: temp_dir2.path().to_string_lossy().to_string(),
        temp_dir: temp_dir2.path().join("tmp").to_string_lossy().to_string(),
        visibility: FfiVisibilityMode::Contacts,
        default_collision_policy: ss_ffi::types::FfiCollisionPolicy::AutoRename,
        identity_key_hex: None,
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
