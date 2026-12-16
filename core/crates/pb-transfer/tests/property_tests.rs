// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Property-based tests for `pb-transfer` using `proptest`.

use pb_crypto::identity::IdentityKeyPair;
use pb_crypto::noise::{
    control_prologue, ControlDialerHandshake, ControlListenerHandshake, HandshakeMsg2Payload,
    HandshakeMsg3Payload, RecordSession,
};
use pb_crypto::sas::sas_commit;
use pb_proto::hello::CipherSuite;
use pb_proto::{FrameFlags, FrameHeader, FrameType};
use pb_transfer::compress::{decompress_bounded, maybe_compress_unit};
use pb_transfer::wire::FramedRecordStream;
use proptest::prelude::*;
use tokio::io::duplex;

fn create_record_session_pair() -> (RecordSession, RecordSession) {
    let dialer_id = IdentityKeyPair::generate().unwrap();
    let listener_id = IdentityKeyPair::generate().unwrap();

    let hello_d = [1u8; 64];
    let hello_l = [2u8; 64];
    let prologue = control_prologue(&hello_d, &hello_l);

    let nonce_i = [10u8; 16];
    let dialer_commit = sas_commit(dialer_id.public_key(), &nonce_i);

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
        nonce_r: [20u8; 16],
        session_id: [30u8; 16],
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        os: None,
        os_version: None,
        display_name: None,
    };

    let mut msg2_buf = [0u8; 2048];
    let len2 = listener.write_msg2(&msg2_payload, &mut msg2_buf).unwrap();
    let _ = dialer.read_msg2(&msg2_buf[..len2]).unwrap();

    let msg3_payload = HandshakeMsg3Payload {
        nonce_i,
        pair_nonce: None,
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        display_name: "test".into(),
        os: None,
        os_version: None,
    };

    let mut msg3_buf = [0u8; 2048];
    let (len3, dialer_outcome) = dialer.write_msg3(&msg3_payload, &mut msg3_buf).unwrap();
    let listener_outcome = listener.read_msg3(&msg3_buf[..len3]).unwrap();

    (
        dialer_outcome.record_session,
        listener_outcome.record_session,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(50))]

    #[test]
    fn prop_framed_stream_roundtrip(
        unit_id in 0u32..10_000,
        offset in 0u64..1_000_000,
        payload in proptest::collection::vec(any::<u8>(), 0..70_000),
    ) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        rt.block_on(async {
            let (rec1, rec2) = create_record_session_pair();
            let (s1, s2) = duplex(512 * 1024);

            let mut client = FramedRecordStream::new(s1, rec1);
            let mut server = FramedRecordStream::new(s2, rec2);

            let header = FrameHeader {
                ty: FrameType::FileChunk,
                flags: FrameFlags::empty(),
                unit_id,
                offset,
                len: payload.len() as u32,
            };

            let send_payload = payload.clone();
            let client_task = tokio::spawn(async move {
                client.send_frame(&header, &send_payload).await.unwrap();
            });

            let (recv_hdr, recv_payload) = server.recv_frame().await.unwrap().unwrap();
            client_task.await.unwrap();

            prop_assert_eq!(recv_hdr, header);
            prop_assert_eq!(&recv_payload[..], &payload[..]);
            Ok(())
        }).unwrap();
    }

    #[test]
    fn prop_compress_decompress_roundtrip(
        data in proptest::collection::vec(any::<u8>(), 0..100_000),
        link_speed_bps in 0u64..500_000_000,
        level in 1i32..=3,
    ) {
        let (processed, is_comp) = maybe_compress_unit(&data, false, link_speed_bps, level);
        if is_comp {
            prop_assert!(processed.len() < data.len());
            let decompressed = decompress_bounded(&processed, data.len()).unwrap();
            prop_assert_eq!(decompressed, data);
        } else {
            prop_assert_eq!(processed, data);
        }
    }
}

// =========================================================================
// E1: Protocol State-Machine Proptest (Arbitrary Frame Ordering)
// =========================================================================

fn frame_type_from_index(idx: u8) -> FrameType {
    match idx % 19 {
        0 => FrameType::Offer,
        1 => FrameType::OfferReply,
        2 => FrameType::ManifestPage,
        3 => FrameType::ManifestAck,
        4 => FrameType::ManifestEnd,
        5 => FrameType::FileChunk,
        6 => FrameType::PackBlock,
        7 => FrameType::SegmentEnd,
        8 => FrameType::PackEnd,
        9 => FrameType::FileEnd,
        10 => FrameType::UnitCommit,
        11 => FrameType::SegmentNack,
        12 => FrameType::FileVerified,
        13 => FrameType::Control,
        14 => FrameType::Ping,
        15 => FrameType::Pong,
        16 => FrameType::Error,
        17 => FrameType::SessionEnd,
        _ => FrameType::Extension(0xE0 + (idx % 16)),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_receiver_state_machine_arbitrary_frame_ordering_never_panics_or_hangs(
        frames in prop::collection::vec(
            (any::<u8>(), any::<u32>(), any::<u32>(), prop::collection::vec(any::<u8>(), 0..96)),
            1..8
        )
    ) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        rt.block_on(async move {
            let dst_tmp = tempfile::TempDir::new().unwrap();
            let storage_provider = std::sync::Arc::new(
                pb_storage::sink::LocalDirStorageProvider::open(dst_tmp.path()).unwrap(),
            );
            let journal_path = dst_tmp.path().join(".peerbolt.journal");
            let journal = std::sync::Arc::new(tokio::sync::Mutex::new(
                pb_storage::journal::Journal::open_or_create(&journal_path).unwrap(),
            ));

            let (c_send_sess, c_recv_sess) = create_record_session_pair();
            let (io_send, io_recv) = tokio::io::duplex(256 * 1024);
            let mut sender_ctrl = FramedRecordStream::new(io_send, c_send_sess);
            let recv_ctrl = FramedRecordStream::new(io_recv, c_recv_sess);

            let rx_tel = std::sync::Arc::new(pb_transfer::telemetry::TransferTelemetry::new());
            let rx_task = tokio::spawn(pb_transfer::pipeline::run_receiver_session(
                recv_ctrl,
                vec![],
                storage_provider,
                journal,
                dst_tmp.path().to_path_buf(),
                [0x77u8; 16],
                rx_tel,
                pb_transfer::pipeline::ReceiverConfig {
            untrusted_quarantine: false,
                    collision_policy: pb_proto::CollisionPolicy::AutoRename,
                    reserve_bytes: 1024,
                    durability: pb_storage::sink::DurabilityMode::Fast,
                    abort_after_committed_segments: None,
                    offer_gate: None,
                },
            ));

            for (ft_idx, entry_id, seg_idx, payload) in frames {
                let hdr = FrameHeader {
                    ty: frame_type_from_index(ft_idx),
                    flags: pb_proto::FrameFlags(0),
                    unit_id: entry_id,
                    offset: seg_idx.into(),
                    len: payload.len() as u32,
                };
                if sender_ctrl.send_frame(&hdr, &payload).await.is_err() {
                    break;
                }
            }
            drop(sender_ctrl);

            let outcome = tokio::time::timeout(std::time::Duration::from_secs(3), rx_task)
                .await
                .expect("receiver state machine must never hang on arbitrary frame ordering");
            let _ = outcome.expect("receiver state machine task must never panic");
        });
    }
}
