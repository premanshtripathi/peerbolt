// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

use peerbolt_ffi::loopback_bridge::LoopbackBridgeEndpoint;
use peerbolt_ffi::types::from_hex;

#[tokio::test]
async fn test_loopback_bridge_hijack_defense() {
    let endpoint = LoopbackBridgeEndpoint::bind()
        .await
        .expect("LoopbackBridgeEndpoint::bind should succeed");

    let (port, token_hex) = endpoint.handshake_info();
    assert!(port > 0);
    assert_eq!(token_hex.len(), 32);

    let valid_token = from_hex(&token_hex).expect("valid token hex");
    assert_eq!(valid_token.len(), 16);

    // 1. Rogue client connection: sends 16 incorrect bytes
    let endpoint_clone = endpoint.clone();
    let rogue_task = tokio::spawn(async move {
        let mut rogue_socket = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("rogue connect");
        let wrong_token = [0x55u8; 16];
        rogue_socket
            .write_all(&wrong_token)
            .await
            .expect("rogue write");
    });

    let rogue_accept = endpoint_clone
        .accept_authenticated(Duration::from_secs(2))
        .await;

    rogue_task.await.expect("rogue task should complete");
    assert!(
        rogue_accept.is_err(),
        "Rogue connection with invalid token must be rejected"
    );
    let err = rogue_accept.unwrap_err();
    assert_eq!(err.code, "AUTH_TOKEN_MISMATCH");

    // 2. Legitimate client connection: sends the authentic 16-byte token
    let endpoint_clone2 = endpoint.clone();
    let valid_task = tokio::spawn(async move {
        let mut valid_socket = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("valid connect");
        valid_socket
            .write_all(&valid_token)
            .await
            .expect("valid write");
    });

    let valid_accept = endpoint_clone2
        .accept_authenticated(Duration::from_secs(2))
        .await;

    valid_task.await.expect("valid task should complete");
    assert!(
        valid_accept.is_ok(),
        "Legitimate connection with authentic token must be accepted"
    );
}

#[tokio::test]
async fn test_swift_awdl_loopback_bridge_hello_stream() {
    use tokio::io::AsyncReadExt;

    let endpoint = LoopbackBridgeEndpoint::bind()
        .await
        .expect("LoopbackBridgeEndpoint::bind should succeed");

    let (port, token_hex) = endpoint.handshake_info();
    let auth_token = from_hex(&token_hex).expect("valid auth token");
    assert_eq!(auth_token.len(), 16);

    // Create a 64-byte Hello packet payload
    let mut hello_bytes = [0u8; 64];
    hello_bytes[0..4].copy_from_slice(b"PBH1"); // Magic
    hello_bytes[4..6].copy_from_slice(&1u16.to_be_bytes()); // proto_min
    hello_bytes[6..8].copy_from_slice(&1u16.to_be_bytes()); // proto_max
    hello_bytes[8] = 0; // Transport role: dialer
    hello_bytes[9] = 0x03; // Cipher caps: AES-GCM + ChaChaPoly
    hello_bytes[10..12].copy_from_slice(&0x0007u16.to_be_bytes()); // Feature bits
    for (i, byte) in hello_bytes.iter_mut().enumerate().skip(12) {
        *byte = (i * 3 % 256) as u8;
    }

    // Spawn simulated Swift task that writes the 16-byte token followed by 64 Hello bytes
    let hello_bytes_clone = hello_bytes;
    let auth_token_clone = auth_token;
    let swift_task = tokio::spawn(async move {
        let mut swift_conn = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("Swift connection to loopback bridge");

        // Write 16-byte token
        swift_conn
            .write_all(&auth_token_clone)
            .await
            .expect("Swift writes auth token");

        // Immediately follow with 64-byte Hello
        swift_conn
            .write_all(&hello_bytes_clone)
            .await
            .expect("Swift writes Hello bytes");
        swift_conn.flush().await.expect("Swift flush");

        // Keep connection open until reader finishes
        tokio::time::sleep(Duration::from_millis(50)).await;
    });

    // Accept authenticated stream on Rust side
    let mut rust_stream = endpoint
        .accept_authenticated(Duration::from_secs(3))
        .await
        .expect("accept authenticated loopback stream");

    // Read exactly 64 bytes
    let mut received_hello = [0u8; 64];
    rust_stream
        .read_exact(&mut received_hello)
        .await
        .expect("read Hello bytes from authenticated stream");

    // Verify exact match of Hello bytes
    assert_eq!(
        received_hello, hello_bytes,
        "Rust engine must read exact 64-byte Hello packet from Swift loopback bridge"
    );

    swift_task.await.expect("swift task should complete");
}
