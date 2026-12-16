// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Integration test: full control and data handshake round-trip with bidirectional record transfer.

use pb_crypto::error::CryptoError;
use pb_crypto::identity::IdentityKeyPair;
use pb_crypto::kdf::data_psk;
use pb_crypto::noise::{
    control_prologue, data_prologue, ControlDialerHandshake, ControlListenerHandshake,
    DataDialerHandshake, DataListenerHandshake, HandshakeMsg2Payload, HandshakeMsg3Payload,
    JoinAckPayload, JoinPayload,
};
use pb_crypto::sas::sas_commit;
use pb_proto::hello::CipherSuite;
use pb_proto::limits::MAX_RECORD_PLAINTEXT;

fn run_full_session(suite: CipherSuite) -> Result<(), CryptoError> {
    let dialer_id = IdentityKeyPair::generate()?;
    let listener_id = IdentityKeyPair::generate()?;

    let hello_dialer = [0x11u8; 64];
    let hello_listener = [0x22u8; 64];
    let ctrl_prologue = control_prologue(&hello_dialer, &hello_listener);

    let nonce_i = [0xaa; 16];
    let dialer_commit = sas_commit(dialer_id.public_key(), &nonce_i);

    // 1. Control Handshake
    let mut ctrl_dialer =
        ControlDialerHandshake::new(dialer_id.secret_key(), suite, &ctrl_prologue)?;
    let mut ctrl_listener = ControlListenerHandshake::new(
        listener_id.secret_key(),
        suite,
        &ctrl_prologue,
        dialer_commit,
    )?;

    let mut msg1_buf = [0u8; 2048];
    let len1 = ctrl_dialer.write_msg1(&mut msg1_buf)?;
    ctrl_listener.read_msg1(&msg1_buf[..len1])?;

    let msg2_payload = HandshakeMsg2Payload {
        nonce_r: [0xbb; 16],
        session_id: [0xcc; 16],
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        os: None,
        os_version: None,
        display_name: None,
    };
    let mut msg2_buf = [0u8; 2048];
    let len2 = ctrl_listener.write_msg2(&msg2_payload, &mut msg2_buf)?;

    let (read_msg2, remote_listener_pub) = ctrl_dialer.read_msg2(&msg2_buf[..len2])?;
    assert_eq!(read_msg2, msg2_payload);
    assert_eq!(&remote_listener_pub, listener_id.public_key());

    let msg3_payload = HandshakeMsg3Payload {
        nonce_i,
        pair_nonce: None,
        app_ver: "1.0.0".into(),
        device_class: "mobile".into(),
        display_name: "Phone".into(),
        os: None,
        os_version: None,
    };
    let mut msg3_buf = [0u8; 2048];
    let (len3, dialer_outcome) = ctrl_dialer.write_msg3(&msg3_payload, &mut msg3_buf)?;

    let listener_outcome = ctrl_listener.read_msg3(&msg3_buf[..len3])?;

    assert_eq!(
        dialer_outcome.handshake_hash,
        listener_outcome.handshake_hash
    );
    assert_eq!(dialer_outcome.session_id, listener_outcome.session_id);
    assert_eq!(dialer_outcome.sas, listener_outcome.sas);
    assert_eq!(dialer_outcome.remote_static_pub, *listener_id.public_key());
    assert_eq!(listener_outcome.remote_static_pub, *dialer_id.public_key());

    let mut ctrl_dialer_rec = dialer_outcome.record_session;
    let mut ctrl_listener_rec = listener_outcome.record_session;

    // 2. Auxiliary Data Handshake (NNpsk0) using derived PSK
    let psk = data_psk(
        &dialer_outcome.handshake_hash,
        &dialer_outcome.session_id,
        1, // conn_index 1
    );

    let data_hello_dialer = [0x33u8; 64];
    let data_hello_listener = [0x44u8; 64];
    let dt_prologue = data_prologue(&data_hello_dialer, &data_hello_listener);

    let mut data_dialer = DataDialerHandshake::new(suite, &psk, &dt_prologue)?;
    let mut data_listener = DataListenerHandshake::new(suite, &psk, &dt_prologue)?;

    let join_payload = JoinPayload {
        conn_index: 1,
        path_hint: "direct_wifi".into(),
    };
    let mut data_msg1_buf = [0u8; 2048];
    let dlen1 = data_dialer.write_msg1(&join_payload, &mut data_msg1_buf)?;

    let read_join = data_listener.read_msg1(&data_msg1_buf[..dlen1])?;
    assert_eq!(read_join, join_payload);

    let join_ack = JoinAckPayload { ok: true };
    let mut data_msg2_buf = [0u8; 2048];
    let (dlen2, mut data_listener_rec) = data_listener.write_msg2(&join_ack, &mut data_msg2_buf)?;

    let (read_ack, mut data_dialer_rec) = data_dialer.read_msg2(&data_msg2_buf[..dlen2])?;
    assert_eq!(read_ack, join_ack);

    // 3. Bidirectional Record Session with MAX_RECORD_PLAINTEXT (65,519 B)
    let max_plaintext_send = vec![0xfe; MAX_RECORD_PLAINTEXT];
    let mut wire_record = Vec::new();

    // Data connection: Dialer -> Listener
    data_dialer_rec.seal_record(&max_plaintext_send, &mut wire_record)?;
    assert_eq!(wire_record.len(), 2 + 65535);

    let mut decrypted = Vec::new();
    data_listener_rec.open_record(&wire_record[2..], &mut decrypted)?;
    assert_eq!(decrypted, max_plaintext_send);
    assert_eq!(data_dialer_rec.tx_records(), 1);
    assert_eq!(data_listener_rec.rx_records(), 1);

    // Data connection: Listener -> Dialer
    let max_plaintext_reply = vec![0x7a; MAX_RECORD_PLAINTEXT];
    let mut reply_wire_record = Vec::new();
    data_listener_rec.seal_record(&max_plaintext_reply, &mut reply_wire_record)?;

    let mut reply_decrypted = Vec::new();
    data_dialer_rec.open_record(&reply_wire_record[2..], &mut reply_decrypted)?;
    assert_eq!(reply_decrypted, max_plaintext_reply);
    assert_eq!(data_listener_rec.tx_records(), 1);
    assert_eq!(data_dialer_rec.rx_records(), 1);

    // Control connection transfer
    let ctrl_msg = b"Control heartbeat payload";
    let mut ctrl_wire = Vec::new();
    ctrl_dialer_rec.seal_record(ctrl_msg, &mut ctrl_wire)?;

    let mut ctrl_decrypted = Vec::new();
    ctrl_listener_rec.open_record(&ctrl_wire[2..], &mut ctrl_decrypted)?;
    assert_eq!(ctrl_decrypted, ctrl_msg);

    Ok(())
}

#[test]
fn test_handshake_roundtrip_aes_gcm() {
    run_full_session(CipherSuite::Aes256Gcm).expect("AES-256-GCM session failed");
}

#[test]
fn test_handshake_roundtrip_chacha_poly() {
    run_full_session(CipherSuite::ChaCha20Poly1305).expect("ChaCha20-Poly1305 session failed");
}
