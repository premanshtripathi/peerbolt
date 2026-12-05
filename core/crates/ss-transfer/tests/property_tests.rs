//! Property-based tests for `ss-transfer` using `proptest`.

use proptest::prelude::*;
use ss_crypto::identity::IdentityKeyPair;
use ss_crypto::noise::{
    control_prologue, ControlDialerHandshake, ControlListenerHandshake, HandshakeMsg2Payload,
    HandshakeMsg3Payload, RecordSession,
};
use ss_crypto::sas::sas_commit;
use ss_proto::hello::CipherSuite;
use ss_proto::{FrameFlags, FrameHeader, FrameType};
use ss_transfer::compress::{decompress_bounded, maybe_compress_unit};
use ss_transfer::wire::FramedRecordStream;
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
