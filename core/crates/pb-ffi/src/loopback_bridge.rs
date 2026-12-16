// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Apple AWDL / Wi-Fi Aware Loopback Bridge Adapter (§8.1).
//!
//! Provides a loopback TCP listener on `127.0.0.1:<ephemeral>` guarded by a single-use
//! 16-byte random authentication token as the first 16 bytes of the stream.
//! This defends against rogue local apps attempting to hijack or inject traffic into the bridge.

use std::sync::Arc;
use std::time::Duration;

use subtle::ConstantTimeEq;
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};

use crate::types::{to_hex, FfiCoreError};

/// Loopback bridge endpoint for bridging native P2P links (AWDL / Wi-Fi Aware) to Rust (§8.1).
#[derive(Clone)]
pub struct LoopbackBridgeEndpoint {
    listener: Arc<TcpListener>,
    port: u16,
    auth_token: [u8; 16],
}

impl LoopbackBridgeEndpoint {
    /// Binds a TCP listener on `127.0.0.1:0` with a cryptographic 16-byte single-use token.
    pub async fn bind() -> Result<Self, FfiCoreError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| FfiCoreError {
                code: "LOOPBACK_BIND_FAILED".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.loopback_bridge.bind".into(),
                detail: Some(format!("Failed to bind loopback TCP listener: {e}")),
            })?;

        let port = listener
            .local_addr()
            .map_err(|e| FfiCoreError {
                code: "LOOPBACK_ADDR_FAILED".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.loopback_bridge.addr".into(),
                detail: Some(e.to_string()),
            })?
            .port();

        let auth_token: [u8; 16] = rand::random();

        Ok(Self {
            listener: Arc::new(listener),
            port,
            auth_token,
        })
    }

    /// Returns the local port bound on 127.0.0.1.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Returns the raw 16-byte authentication token.
    pub fn auth_token(&self) -> [u8; 16] {
        self.auth_token
    }

    /// Returns the 16-byte authentication token formatted as a 32-character lowercase hex string.
    pub fn auth_token_hex(&self) -> String {
        to_hex(&self.auth_token)
    }

    /// Returns the handshake tuple `(port, auth_token_hex)` for transmission to native code.
    pub fn handshake_info(&self) -> (u16, String) {
        (self.port, self.auth_token_hex())
    }

    /// Accepts an incoming connection from 127.0.0.1 and verifies the 16-byte token in constant time.
    ///
    /// Rejects non-loopback connections or connections presenting an invalid token immediately.
    pub async fn accept_authenticated(&self, timeout: Duration) -> Result<TcpStream, FfiCoreError> {
        let accept_fut = async {
            let (mut stream, remote_addr) =
                self.listener.accept().await.map_err(|e| FfiCoreError {
                    code: "LOOPBACK_ACCEPT_FAILED".into(),
                    wire_code: None,
                    retryable: false,
                    message_key: "error.loopback_bridge.accept".into(),
                    detail: Some(e.to_string()),
                })?;

            // 1. Verify remote address is strictly loopback
            if !remote_addr.ip().is_loopback() {
                drop(stream);
                return Err(FfiCoreError {
                    code: "NON_LOOPBACK_REJECTED".into(),
                    wire_code: None,
                    retryable: false,
                    message_key: "error.loopback_bridge.non_loopback".into(),
                    detail: Some(format!(
                        "Rejected connection from non-loopback IP: {remote_addr}"
                    )),
                });
            }

            // 2. Read exactly 16 token bytes
            let mut buf = [0u8; 16];
            stream
                .read_exact(&mut buf)
                .await
                .map_err(|e| FfiCoreError {
                    code: "AUTH_TOKEN_READ_FAILED".into(),
                    wire_code: None,
                    retryable: false,
                    message_key: "error.loopback_bridge.read_token".into(),
                    detail: Some(format!("Failed to read 16 auth token bytes: {e}")),
                })?;

            // 3. Constant-time token verification (§8.1)
            if buf.ct_eq(&self.auth_token).unwrap_u8() != 1 {
                drop(stream);
                return Err(FfiCoreError {
                    code: "AUTH_TOKEN_MISMATCH".into(),
                    wire_code: None,
                    retryable: false,
                    message_key: "error.loopback_bridge.auth_failed".into(),
                    detail: Some("Token mismatch: potential local bridge hijack attempt".into()),
                });
            }

            Ok(stream)
        };

        tokio::time::timeout(timeout, accept_fut)
            .await
            .map_err(|_| FfiCoreError {
                code: "ACCEPT_TIMEOUT".into(),
                wire_code: None,
                retryable: true,
                message_key: "error.loopback_bridge.timeout".into(),
                detail: Some("Timed out waiting for authenticated loopback connection".into()),
            })?
    }
}
