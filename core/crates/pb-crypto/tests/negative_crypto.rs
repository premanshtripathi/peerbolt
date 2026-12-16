// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Negative cryptographic tests for Peerbolt.

use pb_crypto::error::CryptoError;
use pb_crypto::identity::{IdentityKeyPair, PeerId};
use pb_crypto::noise::{
    control_prologue, data_prologue, ControlDialerHandshake, ControlListenerHandshake,
    DataDialerHandshake, DataListenerHandshake, HandshakeMsg2Payload, HandshakeMsg3Payload,
    JoinPayload,
};
use pb_crypto::qr::QrNonceRegistry;
use pb_crypto::sas::sas_commit;
use pb_crypto::trust::{PeerRecord, PeerVerificationResult, TrustLevel, TrustStore};
use pb_proto::hello::CipherSuite;

#[test]
fn test_negative_tampered_hello_prologue_fails_handshake() {
    let dialer_id = IdentityKeyPair::generate().unwrap();
    let listener_id = IdentityKeyPair::generate().unwrap();

    let hello_dialer = [0x11u8; 64];
    let hello_listener = [0x22u8; 64];

    // Dialer prologue uses real hello
    let dialer_prologue = control_prologue(&hello_dialer, &hello_listener);

    // Attacker tampered with one byte of dialer's hello in listener's view
    let mut tampered_hello_dialer = hello_dialer;
    tampered_hello_dialer[10] ^= 0xff;
    let listener_prologue = control_prologue(&tampered_hello_dialer, &hello_listener);

    let mut dialer = ControlDialerHandshake::new(
        dialer_id.secret_key(),
        CipherSuite::ChaCha20Poly1305,
        &dialer_prologue,
    )
    .unwrap();
    let mut listener = ControlListenerHandshake::new(
        listener_id.secret_key(),
        CipherSuite::ChaCha20Poly1305,
        &listener_prologue,
        [0u8; 32],
    )
    .unwrap();

    let mut msg1_buf = [0u8; 2048];
    let len1 = dialer.write_msg1(&mut msg1_buf).unwrap();

    // Message 1 (e) does not authenticate prologue
    listener.read_msg1(&msg1_buf[..len1]).unwrap();

    let msg2_payload = HandshakeMsg2Payload {
        nonce_r: [1u8; 16],
        session_id: [2u8; 16],
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        os: None,
        os_version: None,
        display_name: None,
    };
    let mut msg2_buf = [0u8; 2048];
    let len2 = listener.write_msg2(&msg2_payload, &mut msg2_buf).unwrap();

    // Dialer reading Msg 2 MUST fail because prologue is mixed into the handshake hash,
    // causing an AEAD decrypt error on Message 2!
    let res = dialer.read_msg2(&msg2_buf[..len2]);
    assert!(
        res.is_err(),
        "Handshake must fail when prologue/hello is tampered"
    );
}

#[test]
fn test_negative_tampered_sas_commit_or_nonce_fails_sas_grinding_defense() {
    let dialer_id = IdentityKeyPair::generate().unwrap();
    let listener_id = IdentityKeyPair::generate().unwrap();

    let hello_dialer = [0x11u8; 64];
    let hello_listener = [0x22u8; 64];
    let prologue = control_prologue(&hello_dialer, &hello_listener);

    let genuine_nonce_i = [0x55u8; 16];
    let dialer_commit = sas_commit(dialer_id.public_key(), &genuine_nonce_i);

    let mut dialer = ControlDialerHandshake::new(
        dialer_id.secret_key(),
        CipherSuite::ChaCha20Poly1305,
        &prologue,
    )
    .unwrap();
    let mut listener = ControlListenerHandshake::new(
        listener_id.secret_key(),
        CipherSuite::ChaCha20Poly1305,
        &prologue,
        dialer_commit,
    )
    .unwrap();

    let mut msg1_buf = [0u8; 2048];
    let len1 = dialer.write_msg1(&mut msg1_buf).unwrap();
    listener.read_msg1(&msg1_buf[..len1]).unwrap();

    let msg2_payload = HandshakeMsg2Payload {
        nonce_r: [2u8; 16],
        session_id: [3u8; 16],
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        os: None,
        os_version: None,
        display_name: None,
    };
    let mut msg2_buf = [0u8; 2048];
    let len2 = listener.write_msg2(&msg2_payload, &mut msg2_buf).unwrap();
    dialer.read_msg2(&msg2_buf[..len2]).unwrap();

    // Attacker reveals a different nonce_i in Msg 3 than committed in Hello
    let mut tampered_nonce_i = genuine_nonce_i;
    tampered_nonce_i[0] ^= 0x01;

    let msg3_payload = HandshakeMsg3Payload {
        nonce_i: tampered_nonce_i,
        pair_nonce: None,
        app_ver: "1.0.0".into(),
        device_class: "mobile".into(),
        display_name: "Phone".into(),
        os: None,
        os_version: None,
    };
    let mut msg3_buf = [0u8; 2048];
    let (len3, _dialer_outcome) = dialer.write_msg3(&msg3_payload, &mut msg3_buf).unwrap();

    // Listener MUST reject with SasCommitmentMismatch
    let listener_res = listener.read_msg3(&msg3_buf[..len3]);
    assert!(
        matches!(listener_res, Err(CryptoError::SasCommitmentMismatch)),
        "Expected SasCommitmentMismatch, got {:?}",
        listener_res.err()
    );
}

#[test]
fn test_negative_wrong_data_psk_rejected_on_msg1() {
    let psk1 = [0x11u8; 32];
    let mut psk2 = psk1;
    psk2[0] ^= 0x01; // Wrong PSK

    let hello_dialer = [0x11u8; 64];
    let hello_listener = [0x22u8; 64];
    let prologue = data_prologue(&hello_dialer, &hello_listener);

    let mut data_dialer =
        DataDialerHandshake::new(CipherSuite::ChaCha20Poly1305, &psk1, &prologue).unwrap();
    let mut data_listener =
        DataListenerHandshake::new(CipherSuite::ChaCha20Poly1305, &psk2, &prologue).unwrap();

    let join_payload = JoinPayload {
        conn_index: 1,
        path_hint: "direct".into(),
    };
    let mut msg1_buf = [0u8; 2048];
    let len1 = data_dialer
        .write_msg1(&join_payload, &mut msg1_buf)
        .unwrap();

    // Listener reading Msg 1 with wrong PSK MUST fail AEAD decryption immediately
    let res = data_listener.read_msg1(&msg1_buf[..len1]);
    assert!(
        res.is_err(),
        "Data connection with wrong PSK must be rejected on Msg 1"
    );
}

#[test]
fn test_negative_qr_nonce_replay_and_expiry_rejected() {
    let mut registry = QrNonceRegistry::new();
    let nonce = [0x42u8; 16];
    let exp_time = 1000u64;

    registry.register(nonce, exp_time);

    // 1. Valid first consumption at time 500
    assert!(registry.verify_and_consume(&nonce, 500).is_ok());

    // 2. Replay attempt at time 500 must fail with QrNonceInvalidOrReplayed
    let replay_res = registry.verify_and_consume(&nonce, 500);
    assert!(
        matches!(replay_res, Err(CryptoError::QrNonceInvalidOrReplayed)),
        "Replay must be rejected"
    );

    // 3. Register a new nonce with expiry 2000
    let nonce2 = [0x99u8; 16];
    registry.register(nonce2, 2000);

    // Attempt consumption after expiry (time 2001)
    let expired_res = registry.verify_and_consume(&nonce2, 2001);
    assert!(
        matches!(expired_res, Err(CryptoError::QrExpired)),
        "Expired QR nonce must be rejected"
    );
}

#[test]
fn test_negative_key_changed_detection() {
    let mut store = TrustStore::new();

    let orig_pub = [0x10u8; 32];
    let peer_id = PeerId::from_public_key(&orig_pub);

    store.insert(PeerRecord {
        peer_id,
        static_pub: orig_pub,
        first_seen: 10,
        last_seen: 20,
        last_display_name: "My Tablet".into(),
        level: TrustLevel::Verified,
        auto_accept_policy: None,
        pair_secret: None,
    });

    // Impersonator device with different key claiming "My Tablet"
    let imp_pub = [0x20u8; 32];
    let imp_id = PeerId::from_public_key(&imp_pub);

    let result = store.check_peer(&imp_id, &imp_pub, Some("My Tablet"));
    assert_eq!(
        result,
        PeerVerificationResult::KeyChanged {
            existing_pub: orig_pub
        }
    );
}
