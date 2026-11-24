//! Pre-Auth DoS Limiter and rogue connection rejection tests.
//!
//! Defined in `docs/PLAN_V2.md` (§5.4, §5.7).
//! Tests according to TASK 1.6:
//! - Test 3: Pre-Auth DoS Limiter & Rogue Data Connection Rejection.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use ss_core::limiter::{LimiterError, PreAuthLimiter};
use ss_core::{CollisionPolicy, EngineConfig, SecureShareEngine};
use ss_crypto::kdf::data_psk;
use ss_crypto::noise::{data_prologue, DataDialerHandshake, JoinPayload, MAX_HANDSHAKE_MSG_LEN};
use ss_proto::hello::{
    CipherSuite, Hello, HelloIntent, TransportRole, CIPHER_AES_GCM_HW, CIPHER_CHACHA20_POLY1305,
    FEATURE_MULTIPATH,
};

#[test]
fn test_pre_auth_limiter_concurrency_and_rate_limits() {
    let limiter = PreAuthLimiter::new();
    let ip: IpAddr = "192.168.1.50".parse().unwrap();

    // 1. Concurrent unauthenticated connections capped at 2 per source key (§5.7)
    let g1 = limiter.acquire_connection(ip).unwrap();
    let _g2 = limiter.acquire_connection(ip).unwrap();
    assert_eq!(
        limiter.acquire_connection(ip).unwrap_err(),
        LimiterError::SourceConcurrentLimitExceeded
    );

    // Dropping g1 frees a slot
    drop(g1);
    let _g3 = limiter.acquire_connection(ip).unwrap();

    // 2. Handshake rate limit capped at 3 per second per source (§5.7)
    let ip2: IpAddr = "10.0.0.99".parse().unwrap();
    // 3 rapid requests allowed
    let r1 = limiter.acquire_connection(ip2).unwrap();
    drop(r1);
    let r2 = limiter.acquire_connection(ip2).unwrap();
    drop(r2);
    let r3 = limiter.acquire_connection(ip2).unwrap();
    drop(r3);

    // 4th request in same 1-second window hits rate limit
    let err = limiter.acquire_connection(ip2).unwrap_err();
    assert_eq!(err, LimiterError::SourceRateLimitExceeded);

    // 3. Global concurrent unauthenticated connections capped at 16 (§5.7)
    let global_limiter = PreAuthLimiter::new();
    let mut guards = Vec::new();
    for i in 1..=16 {
        let test_ip: IpAddr = format!("10.1.{}.1", i).parse().unwrap();
        guards.push(global_limiter.acquire_connection(test_ip).unwrap());
    }
    let overflow_ip: IpAddr = "10.1.17.1".parse().unwrap();
    assert_eq!(
        global_limiter.acquire_connection(overflow_ip).unwrap_err(),
        LimiterError::GlobalConcurrentLimitExceeded
    );

    // 4. Session admission limits: at most 1 active incoming transfer session and 4 pending offers (§5.7)
    let _active_sess = global_limiter.acquire_active_session().unwrap();
    assert!(global_limiter.acquire_active_session().is_err());

    let mut pending_offers = Vec::new();
    for _ in 0..4 {
        pending_offers.push(global_limiter.acquire_pending_offer().unwrap());
    }
    assert!(global_limiter.acquire_pending_offer().is_err());
}

#[tokio::test]
async fn test_rogue_data_connection_rejected_by_listener() {
    let dst_temp = tempdir().unwrap();

    let config = EngineConfig {
        display_name: "Security Engine".to_string(),
        listen_port: 0,
        bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_temp.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 1,
        durability: ss_core::DurabilityMode::Safe,
    };
    let engine = SecureShareEngine::start(config).await.unwrap();
    let engine_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), engine.local_port());

    // ==========================================
    // Case A: JoinData with unknown/bogus session_id
    // ==========================================
    let mut rogue_stream = TcpStream::connect(engine_addr).await.unwrap();
    let bogus_session_id = [
        0xde, 0xad, 0xbe, 0xef, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b,
        0x0c,
    ];

    let rogue_hello = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
        feature_bits: FEATURE_MULTIPATH,
        intent: HelloIntent::JoinData,
        sas_commit: [0u8; 32],
        hint: bogus_session_id,
    };

    rogue_stream.write_all(&rogue_hello.encode()).await.unwrap();

    // Listener must immediately close the connection (§5.4: unknown session_id closes immediately)
    let mut read_buf = [0u8; 64];
    let res = timeout(Duration::from_secs(3), rogue_stream.read(&mut read_buf))
        .await
        .unwrap();
    // 0 bytes read means clean EOF / connection closed by listener
    assert_eq!(
        res.unwrap(),
        0,
        "Listener must close stream for unknown session_id"
    );

    // ==========================================
    // Case B: JoinData with valid session_id but wrong PSK
    // ==========================================
    let real_session_id: [u8; 16] = [0x55; 16];
    let real_handshake_hash: [u8; 32] = [0xaa; 32];
    let wrong_psk: [u8; 32] = [0xee; 32];
    let dialer_hello = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
        feature_bits: FEATURE_MULTIPATH,
        intent: HelloIntent::JoinData,
        sas_commit: [0u8; 32],
        hint: real_session_id,
    };
    let listener_hello = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Listener,
        cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
        feature_bits: FEATURE_MULTIPATH,
        intent: HelloIntent::JoinData,
        sas_commit: [0u8; 32],
        hint: real_session_id,
    };
    let dt_prologue = data_prologue(&dialer_hello.encode(), &listener_hello.encode());

    // Dialer uses wrong PSK
    let mut rogue_handshake =
        DataDialerHandshake::new(CipherSuite::ChaCha20Poly1305, &wrong_psk, &dt_prologue).unwrap();
    let mut msg1_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
    let len = rogue_handshake
        .write_msg1(
            &JoinPayload {
                conn_index: 1,
                path_hint: "tcp".into(),
            },
            &mut msg1_buf,
        )
        .unwrap();

    // Correct listener PSK derived from h and session_id
    let correct_psk = data_psk(&real_handshake_hash, &real_session_id, 1);
    let mut listener_handshake = ss_crypto::noise::DataListenerHandshake::new(
        CipherSuite::ChaCha20Poly1305,
        &correct_psk,
        &dt_prologue,
    )
    .unwrap();

    // Listener must fail authentication on message 1 (§5.4)
    let read_res = listener_handshake.read_msg1(&msg1_buf[..len]);
    assert!(
        read_res.is_err(),
        "Listener must reject wrong PSK on Message 1"
    );

    engine.shutdown();
}
