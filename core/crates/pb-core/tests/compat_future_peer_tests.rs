// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Forward/backward protocol compatibility tests (Phase 7 #43b: N5, N6, N7, A10).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use serde::Serialize;
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

use pb_core::{CollisionPolicy, CoreError, EngineConfig, EngineEvent, PeerboltEngine};
use pb_crypto::identity::IdentityKeyPair;
use pb_crypto::kdf::data_psk;
use pb_crypto::noise::{
    control_prologue, data_prologue, local_cipher_caps, ControlDialerHandshake,
    DataDialerHandshake, HandshakeMsg2Payload, HandshakeMsg3Payload, JoinPayload,
    MAX_HANDSHAKE_MSG_LEN,
};
use pb_crypto::sas::sas_commit;
use pb_crypto::trust::{AutoAcceptPolicy, PeerRecord, TrustLevel, TrustStore};
use pb_net::race::CandidateAddr;
use pb_net::LinkClass;
use pb_proto::frame::{FrameFlags, FrameHeader, FrameType, WireErrorCode};
use pb_proto::hello::{
    negotiate, Hello, HelloIntent, TransportRole, FEATURE_MULTIPATH, FEATURE_ZSTD,
};
use pb_proto::messages::{
    Entry, EntryKind, ErrorPayload, Lane, ManifestAckPayload, ManifestEndPayload,
    ManifestPagePayload, OfferFeatures, OfferReply, OfferReplyFeatures, OfferSummary,
    SessionEndPayload,
};
use pb_proto::{decode_cbor, encode_cbor, HELLO_LEN};
use pb_transfer::wire::FramedRecordStream;

#[derive(Serialize)]
struct FutureOfferWithExtraKeys {
    offer_id: [u8; 16],
    summary: OfferSummary,
    features: OfferFeatures,
    future_v2_label: String,
    future_v2_priority: u32,
}

#[derive(Serialize)]
struct FutureMsg3WithExtraKeys {
    nonce_i: [u8; 16],
    pair_nonce: Option<[u8; 16]>,
    app_ver: String,
    device_class: String,
    display_name: String,
    os: Option<String>,
    os_version: Option<String>,
    future_v2_capabilities: Vec<String>,
}

async fn write_hs_msg(stream: &mut TcpStream, msg: &[u8]) {
    let len = (msg.len() as u16).to_be_bytes();
    stream.write_all(&len).await.unwrap();
    stream.write_all(msg).await.unwrap();
}

async fn read_hs_msg(stream: &mut TcpStream) -> Vec<u8> {
    let mut len_buf = [0u8; 2];
    stream.read_exact(&mut len_buf).await.unwrap();
    let len = u16::from_be_bytes(len_buf) as usize;
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).await.unwrap();
    buf
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_simulated_future_v2_peer_completes_clean_v1_transfer() {
    let dst_temp = tempdir().unwrap();
    let v2_id = IdentityKeyPair::generate().unwrap();
    let v1_id = IdentityKeyPair::generate().unwrap();
    let now = 1_760_000_000u64;

    let mut v1_store = TrustStore::new();
    v1_store.insert(PeerRecord {
        peer_id: v2_id.peer_id(),
        static_pub: *v2_id.public_key(),
        first_seen: now,
        last_seen: now,
        last_display_name: "Future v2 Peer".into(),
        level: TrustLevel::Trusted,
        auto_accept_policy: Some(AutoAcceptPolicy::default()),
        pair_secret: None,
    });

    let v1_engine = PeerboltEngine::start_with_state(
        EngineConfig {
            display_name: "v1 Engine".into(),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            default_dest_dir: dst_temp.path().to_path_buf(),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 1,
            durability: pb_core::DurabilityMode::Safe,
        },
        v1_id,
        v1_store,
    )
    .await
    .unwrap();

    let mut v1_events = v1_engine.subscribe_events();
    let v1_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), v1_engine.local_port());

    let mut ctrl_tcp = TcpStream::connect(v1_addr).await.unwrap();
    let nonce_i = [0x5Au8; 16];
    let dialer_hello = Hello {
        proto_min: 1,
        proto_max: 2, // Future v2 peer supporting v1..=v2
        role: TransportRole::Dialer,
        cipher_caps: local_cipher_caps(),
        feature_bits: FEATURE_ZSTD | FEATURE_MULTIPATH | 0x8000, // extra unimplemented future bits
        intent: HelloIntent::Normal,
        sas_commit: sas_commit(v2_id.public_key(), &nonce_i),
        hint: [0u8; 16],
    };
    ctrl_tcp.write_all(&dialer_hello.encode()).await.unwrap();

    let mut listener_hello_bytes = [0u8; HELLO_LEN];
    ctrl_tcp
        .read_exact(&mut listener_hello_bytes)
        .await
        .unwrap();
    let listener_hello = Hello::decode(&listener_hello_bytes).unwrap();

    // Assert N5 & A10 invariants on the v1 engine Hello
    assert_eq!(listener_hello.proto_max, 1);
    assert_eq!(
        listener_hello.feature_bits & FEATURE_MULTIPATH,
        0,
        "v1 engine must not advertise unimplemented FEATURE_MULTIPATH (N5)"
    );
    assert_eq!(
        listener_hello.cipher_caps,
        local_cipher_caps(),
        "v1 engine cipher_caps must reflect runtime CPU features (A10)"
    );

    let negotiated = negotiate(&dialer_hello, &listener_hello).unwrap();
    assert_eq!(negotiated.version, 1);
    assert_eq!(negotiated.common_features, FEATURE_ZSTD);

    // Complete Noise XX handshake with extra unknown CBOR fields in Msg3
    let prologue = control_prologue(&dialer_hello.encode(), &listener_hello.encode());
    let mut hs =
        ControlDialerHandshake::new(v2_id.secret_key(), negotiated.cipher_suite, &prologue)
            .unwrap();
    let mut msg1_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
    let len1 = hs.write_msg1(&mut msg1_buf).unwrap();
    write_hs_msg(&mut ctrl_tcp, &msg1_buf[..len1]).await;

    let msg2_bytes = read_hs_msg(&mut ctrl_tcp).await;
    let (msg2, _remote_pub): (HandshakeMsg2Payload, [u8; 32]) = hs.read_msg2(&msg2_bytes).unwrap();

    let future_msg3 = FutureMsg3WithExtraKeys {
        nonce_i,
        pair_nonce: None,
        app_ver: "2.0.0-future".into(),
        device_class: "desktop".into(),
        display_name: "Future v2 Peer".into(),
        os: Some("linux".into()),
        os_version: Some("26.04".into()),
        future_v2_capabilities: vec!["delta-sync".into()],
    };
    let future_msg3_cbor = encode_cbor(&future_msg3).unwrap();
    let decoded_v1_msg3: HandshakeMsg3Payload = decode_cbor(&future_msg3_cbor).unwrap();
    let mut msg3_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
    let (len3, hs_outcome) = hs.write_msg3(&decoded_v1_msg3, &mut msg3_buf).unwrap();
    write_hs_msg(&mut ctrl_tcp, &msg3_buf[..len3]).await;

    let mut ctrl = FramedRecordStream::new(ctrl_tcp, hs_outcome.record_session);

    // Step 4 (§5.4): Dial auxiliary JoinData stream BEFORE Offer so listener proceeds to step 5
    let mut data_tcp = TcpStream::connect(v1_addr).await.unwrap();
    let join_dialer_hello = Hello {
        proto_min: 1,
        proto_max: 2,
        role: TransportRole::Dialer,
        cipher_caps: local_cipher_caps(),
        feature_bits: 0x4000,
        intent: HelloIntent::JoinData,
        sas_commit: [0u8; 32],
        hint: msg2.session_id,
    };
    data_tcp
        .write_all(&join_dialer_hello.encode())
        .await
        .unwrap();
    let mut join_listener_buf = [0u8; HELLO_LEN];
    data_tcp.read_exact(&mut join_listener_buf).await.unwrap();
    let dt_prologue = data_prologue(&join_dialer_hello.encode(), &join_listener_buf);
    let psk = data_psk(&hs_outcome.handshake_hash, &msg2.session_id, 1);
    let mut data_hs =
        DataDialerHandshake::new(negotiated.cipher_suite, &psk, &dt_prologue).unwrap();
    let mut jmsg1 = [0u8; MAX_HANDSHAKE_MSG_LEN];
    let jlen1 = data_hs
        .write_msg1(
            &JoinPayload {
                conn_index: 1,
                path_hint: "loopback".into(),
            },
            &mut jmsg1,
        )
        .unwrap();
    write_hs_msg(&mut data_tcp, &jmsg1[..jlen1]).await;
    let jmsg2 = read_hs_msg(&mut data_tcp).await;
    let (_jack, data_rec) = data_hs.read_msg2(&jmsg2).unwrap();
    let mut data_stream = FramedRecordStream::new(data_tcp, data_rec);

    // Send ignorable extension frame 0xE5 on control stream BEFORE Offer
    let ext_ctrl_hdr = FrameHeader {
        ty: FrameType::Extension(0xE5),
        flags: FrameFlags::empty(),
        unit_id: 0,
        offset: 0,
        len: 12,
    };
    ctrl.send_frame(&ext_ctrl_hdr, b"v2-ctrl-meta")
        .await
        .unwrap();

    // Send Offer with extra unknown CBOR keys (N7 additive compatibility)
    let file_bytes = b"hello from a future v2 peer over v1 compatibility!".to_vec();
    let file_hash = *blake3::hash(&file_bytes).as_bytes();
    let future_offer = FutureOfferWithExtraKeys {
        offer_id: [0x11u8; 16],
        summary: OfferSummary {
            root_names: vec!["future_v2.txt".into()],
            files_est: 1,
            dirs_est: 0,
            bytes_est: file_bytes.len() as u64,
            estimate_final: true,
            has_executables_hint: false,
        },
        features: OfferFeatures::default(),
        future_v2_label: "priority-high".into(),
        future_v2_priority: 99,
    };
    ctrl.send_cbor(FrameType::Offer, 0, 0, &future_offer)
        .await
        .unwrap();

    let (reply_hdr, reply): (FrameHeader, OfferReply) = ctrl.recv_cbor().await.unwrap().unwrap();
    assert_eq!(reply_hdr.ty, FrameType::OfferReply);
    assert!(reply.accept, "Trusted v2 peer offer must auto-accept");

    // Send ignorable extension frame 0xE5 BEFORE ManifestPage
    ctrl.send_frame(&ext_ctrl_hdr, b"v2-mfst-meta")
        .await
        .unwrap();

    let page = ManifestPagePayload {
        page_no: 0,
        entries: vec![Entry {
            id: 1,
            kind: EntryKind::File,
            path: "future_v2.txt".into(),
            size: file_bytes.len() as u64,
            mtime_ns: 1_760_000_000_000_000_000,
            mode_flags: 0,
            lane: Lane::Segmented,
        }],
        packs: vec![],
    };
    ctrl.send_cbor(FrameType::ManifestPage, 0, 0, &page)
        .await
        .unwrap();
    let (ack_hdr, ack): (FrameHeader, ManifestAckPayload) =
        ctrl.recv_cbor().await.unwrap().unwrap();
    assert_eq!(ack_hdr.ty, FrameType::ManifestAck);
    assert_eq!(ack.page_no, 0);

    let manifest_end = ManifestEndPayload {
        total_pages: 1,
        total_entries: 1,
    };
    ctrl.send_cbor(FrameType::ManifestEnd, 1, 1, &manifest_end)
        .await
        .unwrap();

    // Send ignorable extension frame 0xEE on data stream
    let ext_data_hdr = FrameHeader {
        ty: FrameType::Extension(0xEE),
        flags: FrameFlags::empty(),
        unit_id: 1,
        offset: 0,
        len: 10,
    };
    data_stream
        .send_frame(&ext_data_hdr, b"v2-data-ex")
        .await
        .unwrap();

    // Send file via FileChunk + SegmentEnd + FileEnd
    let chunk_hdr = FrameHeader {
        ty: FrameType::FileChunk,
        flags: FrameFlags::empty(),
        unit_id: 1,
        offset: 0,
        len: file_bytes.len() as u32,
    };
    data_stream
        .send_frame(&chunk_hdr, &file_bytes)
        .await
        .unwrap();

    // Single-segment files carry the root BLAKE3 hash in SegmentEnd (§6.10)
    let seg_end_hdr = FrameHeader {
        ty: FrameType::SegmentEnd,
        flags: FrameFlags::empty(),
        unit_id: 1,
        offset: 0,
        len: 32,
    };
    data_stream
        .send_frame(&seg_end_hdr, &file_hash)
        .await
        .unwrap();

    let (commit_hdr, _) = data_stream.recv_frame().await.unwrap().unwrap();
    assert_eq!(commit_hdr.ty, FrameType::UnitCommit);

    let file_end_hdr = FrameHeader {
        ty: FrameType::FileEnd,
        flags: FrameFlags::empty(),
        unit_id: 1,
        offset: file_bytes.len() as u64,
        len: 32,
    };
    data_stream
        .send_frame(&file_end_hdr, &file_hash)
        .await
        .unwrap();

    let (verified_hdr, _) = data_stream.recv_frame().await.unwrap().unwrap();
    assert_eq!(verified_hdr.ty, FrameType::FileVerified);

    // Close cleanly with SessionEnd (after another ignorable control extension frame)
    ctrl.send_frame(&ext_ctrl_hdr, b"v2-end-metas")
        .await
        .unwrap();
    ctrl.send_cbor(
        FrameType::SessionEnd,
        0,
        0,
        &SessionEndPayload {
            files_transferred: 1,
            bytes_transferred: file_bytes.len() as u64,
            failures: 0,
        },
    )
    .await
    .unwrap();
    let (end_hdr, _): (FrameHeader, SessionEndPayload) = ctrl.recv_cbor().await.unwrap().unwrap();
    assert_eq!(end_hdr.ty, FrameType::SessionEnd);

    timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(EngineEvent::SessionCompleted { files: 1, .. }) = v1_events.recv().await {
                break;
            }
        }
    })
    .await
    .expect("v1 engine should complete transfer from simulated v2 peer");

    assert_eq!(
        std::fs::read(dst_temp.path().join("future_v2.txt")).unwrap(),
        file_bytes
    );

    v1_engine.shutdown_and_wait().await;
}

#[test]
fn test_future_unknown_wire_error_codes_decode_in_messages() {
    let reply = OfferReply {
        accept: false,
        reject_reason: Some(WireErrorCode::Unknown(0x42)),
        dest: None,
        limits: None,
        features: OfferReplyFeatures::default(),
    };
    let encoded = encode_cbor(&reply).unwrap();
    let decoded: OfferReply = decode_cbor(&encoded).unwrap();
    assert_eq!(decoded.reject_reason, Some(WireErrorCode::Unknown(0x42)));

    let err_payload = ErrorPayload {
        code: WireErrorCode::Unknown(0x99),
        detail: "future error".into(),
    };
    let encoded_err = encode_cbor(&err_payload).unwrap();
    let decoded_err: ErrorPayload = decode_cbor(&encoded_err).unwrap();
    assert_eq!(decoded_err.code, WireErrorCode::Unknown(0x99));
    assert_eq!(decoded_err.code.as_u8(), 0x99);
    assert_eq!(decoded_err.code.name(), "E_UNKNOWN");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_incompatible_v2_only_peer_returns_e_version() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut buf = [0u8; HELLO_LEN];
            let _ = sock.read_exact(&mut buf).await;
            let v2_only_hello = Hello {
                proto_min: 2,
                proto_max: 2,
                role: TransportRole::Listener,
                cipher_caps: local_cipher_caps(),
                feature_bits: FEATURE_ZSTD,
                intent: HelloIntent::Normal,
                sas_commit: [0u8; 32],
                hint: [0u8; 16],
            };
            let _ = sock.write_all(&v2_only_hello.encode()).await;
        }
    });

    let tmp = tempdir().unwrap();
    let src_file = tmp.path().join("sample.txt");
    std::fs::write(&src_file, b"version test").unwrap();

    let engine = PeerboltEngine::start(EngineConfig {
        display_name: "v1 Dialer".into(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: tmp.path().join("dst"),
        ..Default::default()
    })
    .await
    .unwrap();

    let cand = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: addr,
        link_class: LinkClass::Wifi5or6GHz,
        est_bps: 100_000_000,
    };

    let err = engine
        .send_files(vec![cand], vec![src_file], None)
        .await
        .expect_err("Dialing a v2-only peer must fail with E_VERSION");

    match err {
        CoreError::Wire { code, .. } => {
            assert_eq!(
                code,
                WireErrorCode::Version,
                "Expected WireErrorCode::Version (0x02), got {code:?}"
            );
        }
        other => panic!("Expected CoreError::Wire(Version), got {other:?}"),
    }

    engine.shutdown_and_wait().await;
}
