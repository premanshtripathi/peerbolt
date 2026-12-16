// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Noise handshakes (`XX` and `NNpsk0`) and L2 encrypted record layer.
//!
//! Normative according to `docs/PLAN_V2.md` (§5.2–§5.4, §5.8, §6.2, Appendix B.3).

use std::fmt;

use pb_proto::hello::CipherSuite;
use pb_proto::limits::{
    AEAD_TAG_LEN, MAX_RECORD_CIPHERTEXT, MAX_RECORD_PLAINTEXT, PROLOGUE_LABEL, PROLOGUE_LABEL_DATA,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
pub use snow::resolvers::CryptoResolver;
use snow::resolvers::{DefaultResolver, FallbackResolver, RingResolver};
use snow::Builder;

use crate::error::CryptoError;
use crate::sas::{derive_sas, verify_sas_commit, SasCode};

/// Maximum allowable handshake message size on the wire (2 KiB).
pub const MAX_HANDSHAKE_MSG_LEN: usize = 2048;

/// Returns the normative `Hello.cipher_caps` bitmask for the current CPU (A10).
///
/// Advertises `CIPHER_AES_GCM_HW` if and only if runtime CPU detection confirms
/// hardware AES + carryless multiplication; always advertises `CIPHER_CHACHA20_POLY1305`.
#[inline]
#[must_use]
pub fn local_cipher_caps() -> u8 {
    if has_hw_aes() {
        pb_proto::CIPHER_AES_GCM_HW | pb_proto::CIPHER_CHACHA20_POLY1305
    } else {
        pb_proto::CIPHER_CHACHA20_POLY1305
    }
}

/// Returns true if the host CPU supports hardware-accelerated AES and carryless multiplication.
#[inline]
pub fn has_hw_aes() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        is_x86_feature_detected!("aes") && is_x86_feature_detected!("pclmulqdq")
    }
    #[cfg(target_arch = "aarch64")]
    {
        std::arch::is_aarch64_feature_detected!("aes")
            && std::arch::is_aarch64_feature_detected!("pmull")
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        false
    }
}

/// Constructs the normative prologue for control connections (`b"PBSP1" || dialer_hello || listener_hello`).
pub fn control_prologue(hello_dialer: &[u8; 64], hello_listener: &[u8; 64]) -> Vec<u8> {
    let mut p = Vec::with_capacity(PROLOGUE_LABEL.len() + 128);
    p.extend_from_slice(PROLOGUE_LABEL);
    p.extend_from_slice(hello_dialer);
    p.extend_from_slice(hello_listener);
    p
}

/// Constructs the normative prologue for parallel data connections (`b"PBSP1-data" || dialer_hello || listener_hello`).
pub fn data_prologue(hello_dialer: &[u8; 64], hello_listener: &[u8; 64]) -> Vec<u8> {
    let mut p = Vec::with_capacity(PROLOGUE_LABEL_DATA.len() + 128);
    p.extend_from_slice(PROLOGUE_LABEL_DATA);
    p.extend_from_slice(hello_dialer);
    p.extend_from_slice(hello_listener);
    p
}

/// Helper function to format the Noise protocol pattern string.
pub fn noise_pattern_name(pattern: &str, suite: CipherSuite) -> String {
    let cipher_str = match suite {
        CipherSuite::Aes256Gcm => "AESGCM",
        CipherSuite::ChaCha20Poly1305 => "ChaChaPoly",
    };
    format!("Noise_{}_25519_{}_BLAKE2s", pattern, cipher_str)
}

/// Constructs the default hardware-accelerated Noise crypto resolver.
///
/// Combines `RingResolver` (accelerating AES-GCM, ChaChaPoly, and X25519)
/// with `DefaultResolver` fallback (for BLAKE2s) per ADR-05.
pub fn default_noise_resolver() -> Box<dyn CryptoResolver + Send> {
    Box::new(FallbackResolver::new(
        Box::new(RingResolver),
        Box::new(DefaultResolver),
    ))
}

/// Constructs the pure DefaultResolver (RustCrypto) without hardware acceleration.
pub fn pure_default_noise_resolver() -> Box<dyn CryptoResolver + Send> {
    Box::new(DefaultResolver)
}

/// Summary of the active Noise cryptographic backend and CPU acceleration capabilities (#19).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CryptoBackendInfo {
    /// Active Snow crypto resolver stack.
    pub resolver: &'static str,
    /// Whether runtime CPU detection confirmed hardware AES-GCM + carryless multiply.
    pub hardware_aes_gcm: bool,
    /// Preferred cipher suite when paired with a peer supporting the same capability.
    pub preferred_cipher: &'static str,
}

/// Returns the active Noise cryptographic backend summary for diagnostics and telemetry (#19).
#[must_use]
pub fn active_crypto_backend_info() -> CryptoBackendInfo {
    let hw_aes = has_hw_aes();
    CryptoBackendInfo {
        resolver: "RingResolver+DefaultFallback",
        hardware_aes_gcm: hw_aes,
        preferred_cipher: if hw_aes {
            "AES-256-GCM"
        } else {
            "ChaCha20-Poly1305"
        },
    }
}

/// CBOR payload exchanged in Message 2 of the control Noise `XX` handshake.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandshakeMsg2Payload {
    /// 16-byte random responder nonce for SAS derivation.
    pub nonce_r: [u8; 16],
    /// 16-byte random session ID chosen by the responder.
    pub session_id: [u8; 16],
    /// Peerbolt application version string.
    pub app_ver: String,
    /// Device classification string (e.g. "desktop", "mobile").
    pub device_class: String,
    /// Operating system family (e.g. "linux", "android", "windows", "macos", "ios").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    /// Optional coarse OS version (e.g. "Ubuntu 26.04", "Android 13", "Windows 11", "macOS 15").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os_version: Option<String>,
    /// Optional responder display name (omitted during untrusted probes in TrustedOnly mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

/// CBOR payload exchanged in Message 3 of the control Noise `XX` handshake.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandshakeMsg3Payload {
    /// 16-byte random initiator nonce for SAS derivation and commitment reveal.
    pub nonce_i: [u8; 16],
    /// Optional single-use QR pairing nonce if pairing via QR code.
    pub pair_nonce: Option<[u8; 16]>,
    /// Peerbolt application version string.
    pub app_ver: String,
    /// Device classification string.
    pub device_class: String,
    /// Human-readable device display name.
    pub display_name: String,
    /// Operating system family (e.g. "linux", "android", "windows", "macos", "ios").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    /// Optional coarse OS version (e.g. "Ubuntu 26.04", "Android 13", "Windows 11", "macOS 15").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os_version: Option<String>,
}

/// CBOR payload sent in Message 1 of an auxiliary data connection handshake (`NNpsk0`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinPayload {
    /// Connection index (1..=16).
    pub conn_index: u8,
    /// Path or interface hint.
    pub path_hint: String,
}

/// CBOR acknowledgement payload returned in Message 2 of an auxiliary data connection handshake.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinAckPayload {
    /// True if data connection accepted and bound to the session.
    pub ok: bool,
}

/// The successful outcome of a primary control connection handshake.
pub struct ControlHandshakeOutcome {
    /// The transport record session for bi-directional encrypted frames.
    pub record_session: RecordSession,
    /// Final 32-byte Noise handshake hash `h`.
    pub handshake_hash: [u8; 32],
    /// Verified remote peer static public key.
    pub remote_static_pub: [u8; 32],
    /// 16-byte session identifier chosen by listener.
    pub session_id: [u8; 16],
    /// Derived short authentication string (SAS).
    pub sas: SasCode,
    /// Handshake message 2 payload.
    pub msg2: HandshakeMsg2Payload,
    /// Handshake message 3 payload.
    pub msg3: HandshakeMsg3Payload,
}

impl fmt::Debug for ControlHandshakeOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ControlHandshakeOutcome")
            .field("remote_static_pub", &self.remote_static_pub)
            .field("session_id", &self.session_id)
            .field("sas", &self.sas)
            .field("msg2", &self.msg2)
            .field("msg3", &self.msg3)
            .finish()
    }
}

/// Step-by-step synchronous driver for the dialer (initiator) of the primary control Noise `XX` handshake.
pub struct ControlDialerHandshake {
    state: snow::HandshakeState,
    msg2_payload: Option<HandshakeMsg2Payload>,
    remote_static_pub: Option<[u8; 32]>,
}

impl ControlDialerHandshake {
    /// Initializes a new control dialer handshake state using the default hardware-accelerated resolver.
    pub fn new(
        static_sk: &[u8; 32],
        suite: CipherSuite,
        prologue: &[u8],
    ) -> Result<Self, CryptoError> {
        Self::new_with_resolver(static_sk, suite, prologue, default_noise_resolver())
    }

    /// Initializes a new control dialer handshake state with a specified crypto resolver.
    pub fn new_with_resolver(
        static_sk: &[u8; 32],
        suite: CipherSuite,
        prologue: &[u8],
        resolver: Box<dyn CryptoResolver + Send>,
    ) -> Result<Self, CryptoError> {
        let pattern = noise_pattern_name("XX", suite);
        let params = pattern
            .parse()
            .map_err(|e| CryptoError::Other(format!("Failed to parse Noise params: {e}")))?;
        let state = Builder::with_resolver(params, resolver)
            .local_private_key(static_sk)
            .prologue(prologue)
            .build_initiator()?;

        Ok(Self {
            state,
            msg2_payload: None,
            remote_static_pub: None,
        })
    }

    /// Writes Message 1 (`e`) into `out`.
    pub fn write_msg1(&mut self, out: &mut [u8]) -> Result<usize, CryptoError> {
        let written = self.state.write_message(&[], out)?;
        if written > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: written,
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }
        Ok(written)
    }

    /// Reads Message 2 (`e, ee, s, es` + encrypted payload) from `msg2`.
    /// Returns the decoded payload and the remote responder static public key.
    pub fn read_msg2(
        &mut self,
        msg2: &[u8],
    ) -> Result<(HandshakeMsg2Payload, [u8; 32]), CryptoError> {
        if msg2.len() > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: msg2.len(),
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }

        let mut payload_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
        let len = self.state.read_message(msg2, &mut payload_buf)?;

        let payload: HandshakeMsg2Payload = decode_cbor_payload(&payload_buf[..len])?;
        let remote = self
            .state
            .get_remote_static()
            .ok_or(CryptoError::MissingRemoteStaticKey)?;
        if remote.len() != 32 {
            return Err(CryptoError::InvalidRemoteStaticKey);
        }

        let mut remote_pub = [0u8; 32];
        remote_pub.copy_from_slice(remote);

        self.msg2_payload = Some(payload.clone());
        self.remote_static_pub = Some(remote_pub);

        Ok((payload, remote_pub))
    }

    /// Writes Message 3 (`s, se` + encrypted payload) into `out` and transitions into transport mode.
    pub fn write_msg3(
        mut self,
        payload: &HandshakeMsg3Payload,
        out: &mut [u8],
    ) -> Result<(usize, ControlHandshakeOutcome), CryptoError> {
        let payload_bytes = encode_cbor_payload(payload)?;
        let written = self.state.write_message(&payload_bytes, out)?;
        if written > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: written,
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }

        let h_slice = self.state.get_handshake_hash();
        let mut handshake_hash = [0u8; 32];
        handshake_hash.copy_from_slice(h_slice);

        let msg2 = self
            .msg2_payload
            .take()
            .ok_or_else(|| CryptoError::Other("Missing msg2 state".into()))?;
        let remote_static_pub = self
            .remote_static_pub
            .ok_or(CryptoError::MissingRemoteStaticKey)?;

        let sas = derive_sas(&handshake_hash, &payload.nonce_i, &msg2.nonce_r);
        let transport = self.state.into_transport_mode()?;
        let record_session = RecordSession::new(transport);

        let outcome = ControlHandshakeOutcome {
            record_session,
            handshake_hash,
            remote_static_pub,
            session_id: msg2.session_id,
            sas,
            msg2,
            msg3: payload.clone(),
        };

        Ok((written, outcome))
    }
}

/// Step-by-step synchronous driver for the listener (responder) of the primary control Noise `XX` handshake.
pub struct ControlListenerHandshake {
    state: snow::HandshakeState,
    dialer_sas_commit: [u8; 32],
    msg2_payload: Option<HandshakeMsg2Payload>,
}

impl ControlListenerHandshake {
    /// Initializes a new control listener handshake state using the default hardware-accelerated resolver.
    pub fn new(
        static_sk: &[u8; 32],
        suite: CipherSuite,
        prologue: &[u8],
        dialer_sas_commit: [u8; 32],
    ) -> Result<Self, CryptoError> {
        Self::new_with_resolver(
            static_sk,
            suite,
            prologue,
            dialer_sas_commit,
            default_noise_resolver(),
        )
    }

    /// Initializes a new control listener handshake state with a specified crypto resolver.
    pub fn new_with_resolver(
        static_sk: &[u8; 32],
        suite: CipherSuite,
        prologue: &[u8],
        dialer_sas_commit: [u8; 32],
        resolver: Box<dyn CryptoResolver + Send>,
    ) -> Result<Self, CryptoError> {
        let pattern = noise_pattern_name("XX", suite);
        let params = pattern
            .parse()
            .map_err(|e| CryptoError::Other(format!("Failed to parse Noise params: {e}")))?;
        let state = Builder::with_resolver(params, resolver)
            .local_private_key(static_sk)
            .prologue(prologue)
            .build_responder()?;

        Ok(Self {
            state,
            dialer_sas_commit,
            msg2_payload: None,
        })
    }

    /// Reads Message 1 (`e`) from `msg1`.
    pub fn read_msg1(&mut self, msg1: &[u8]) -> Result<(), CryptoError> {
        if msg1.len() > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: msg1.len(),
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }
        let mut dummy = [0u8; MAX_HANDSHAKE_MSG_LEN];
        self.state.read_message(msg1, &mut dummy)?;
        Ok(())
    }

    /// Writes Message 2 (`e, ee, s, es` + encrypted payload) into `out`.
    pub fn write_msg2(
        &mut self,
        payload: &HandshakeMsg2Payload,
        out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        let payload_bytes = encode_cbor_payload(payload)?;
        let written = self.state.write_message(&payload_bytes, out)?;
        if written > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: written,
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }
        self.msg2_payload = Some(payload.clone());
        Ok(written)
    }

    /// Reads Message 3 (`s, se` + encrypted payload) from `msg3`, validates SAS commitment,
    /// and transitions into transport mode.
    pub fn read_msg3(mut self, msg3: &[u8]) -> Result<ControlHandshakeOutcome, CryptoError> {
        if msg3.len() > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: msg3.len(),
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }

        let mut payload_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
        let len = self.state.read_message(msg3, &mut payload_buf)?;

        let msg3_payload: HandshakeMsg3Payload = decode_cbor_payload(&payload_buf[..len])?;
        let remote = self
            .state
            .get_remote_static()
            .ok_or(CryptoError::MissingRemoteStaticKey)?;
        if remote.len() != 32 {
            return Err(CryptoError::InvalidRemoteStaticKey);
        }

        let mut remote_static_pub = [0u8; 32];
        remote_static_pub.copy_from_slice(remote);

        // Commit-before-reveal SAS verification (if dialer provided a commitment)
        if self.dialer_sas_commit != [0u8; 32]
            && !verify_sas_commit(
                &self.dialer_sas_commit,
                &remote_static_pub,
                &msg3_payload.nonce_i,
            )
        {
            return Err(CryptoError::SasCommitmentMismatch);
        }

        let h_slice = self.state.get_handshake_hash();
        let mut handshake_hash = [0u8; 32];
        handshake_hash.copy_from_slice(h_slice);

        let msg2 = self
            .msg2_payload
            .take()
            .ok_or_else(|| CryptoError::Other("Missing msg2 state".into()))?;

        let sas = derive_sas(&handshake_hash, &msg3_payload.nonce_i, &msg2.nonce_r);
        let transport = self.state.into_transport_mode()?;
        let record_session = RecordSession::new(transport);

        Ok(ControlHandshakeOutcome {
            record_session,
            handshake_hash,
            remote_static_pub,
            session_id: msg2.session_id,
            sas,
            msg2,
            msg3: msg3_payload,
        })
    }
}

/// Step-by-step driver for the dialer of a parallel data connection using `NNpsk0`.
pub struct DataDialerHandshake {
    state: snow::HandshakeState,
}

impl DataDialerHandshake {
    /// Initializes a new data dialer handshake using the pre-shared key derived from the control connection.
    pub fn new(suite: CipherSuite, psk: &[u8; 32], prologue: &[u8]) -> Result<Self, CryptoError> {
        Self::new_with_resolver(suite, psk, prologue, default_noise_resolver())
    }

    /// Initializes a new data dialer handshake with a specified crypto resolver.
    pub fn new_with_resolver(
        suite: CipherSuite,
        psk: &[u8; 32],
        prologue: &[u8],
        resolver: Box<dyn CryptoResolver + Send>,
    ) -> Result<Self, CryptoError> {
        let pattern = noise_pattern_name("NNpsk0", suite);
        let params = pattern
            .parse()
            .map_err(|e| CryptoError::Other(format!("Failed to parse Noise params: {e}")))?;
        let state = Builder::with_resolver(params, resolver)
            .psk(0, psk)
            .prologue(prologue)
            .build_initiator()?;

        Ok(Self { state })
    }

    /// Writes Message 1 (`JoinPayload` encrypted under the PSK) into `out`.
    pub fn write_msg1(
        &mut self,
        payload: &JoinPayload,
        out: &mut [u8],
    ) -> Result<usize, CryptoError> {
        let payload_bytes = encode_cbor_payload(payload)?;
        let written = self.state.write_message(&payload_bytes, out)?;
        if written > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: written,
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }
        Ok(written)
    }

    /// Reads Message 2 (`JoinAckPayload`) from `msg2` and transitions into transport mode.
    pub fn read_msg2(
        mut self,
        msg2: &[u8],
    ) -> Result<(JoinAckPayload, RecordSession), CryptoError> {
        if msg2.len() > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: msg2.len(),
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }

        let mut payload_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
        let len = self.state.read_message(msg2, &mut payload_buf)?;

        let ack: JoinAckPayload = decode_cbor_payload(&payload_buf[..len])?;
        let transport = self.state.into_transport_mode()?;
        Ok((ack, RecordSession::new(transport)))
    }
}

/// Step-by-step driver for the listener of a parallel data connection using `NNpsk0`.
pub struct DataListenerHandshake {
    state: snow::HandshakeState,
}

impl DataListenerHandshake {
    /// Initializes a new data listener handshake using the pre-shared key derived from the control connection.
    pub fn new(suite: CipherSuite, psk: &[u8; 32], prologue: &[u8]) -> Result<Self, CryptoError> {
        Self::new_with_resolver(suite, psk, prologue, default_noise_resolver())
    }

    /// Initializes a new data listener handshake with a specified crypto resolver.
    pub fn new_with_resolver(
        suite: CipherSuite,
        psk: &[u8; 32],
        prologue: &[u8],
        resolver: Box<dyn CryptoResolver + Send>,
    ) -> Result<Self, CryptoError> {
        let pattern = noise_pattern_name("NNpsk0", suite);
        let params = pattern
            .parse()
            .map_err(|e| CryptoError::Other(format!("Failed to parse Noise params: {e}")))?;
        let state = Builder::with_resolver(params, resolver)
            .psk(0, psk)
            .prologue(prologue)
            .build_responder()?;

        Ok(Self { state })
    }

    /// Reads Message 1 from `msg1`, validating the PSK and returning the decoded `JoinPayload`.
    pub fn read_msg1(&mut self, msg1: &[u8]) -> Result<JoinPayload, CryptoError> {
        if msg1.len() > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: msg1.len(),
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }

        let mut payload_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
        let len = self.state.read_message(msg1, &mut payload_buf)?;

        let join: JoinPayload = decode_cbor_payload(&payload_buf[..len])?;
        Ok(join)
    }

    /// Writes Message 2 (`JoinAckPayload`) into `out` and transitions into transport mode.
    pub fn write_msg2(
        mut self,
        payload: &JoinAckPayload,
        out: &mut [u8],
    ) -> Result<(usize, RecordSession), CryptoError> {
        let payload_bytes = encode_cbor_payload(payload)?;
        let written = self.state.write_message(&payload_bytes, out)?;
        if written > MAX_HANDSHAKE_MSG_LEN {
            return Err(CryptoError::HandshakeMessageTooLarge {
                size: written,
                max: MAX_HANDSHAKE_MSG_LEN,
            });
        }

        let transport = self.state.into_transport_mode()?;
        Ok((written, RecordSession::new(transport)))
    }
}

/// Encrypted transport record layer wrapping `snow::TransportState`.
///
/// Handles 2-byte big-endian framing, maximum record boundaries, and deterministic rekeying
/// after every 2^20 records (approx. 64 GiB).
pub struct RecordSession {
    transport: snow::TransportState,
    tx_records: u64,
    rx_records: u64,
    tx_scratch: Vec<u8>,
    rx_scratch: Vec<u8>,
}

impl RecordSession {
    /// Creates a new `RecordSession` from an initialized `snow::TransportState`.
    pub fn new(transport: snow::TransportState) -> Self {
        Self {
            transport,
            tx_records: 0,
            rx_records: 0,
            tx_scratch: vec![0u8; MAX_RECORD_CIPHERTEXT],
            rx_scratch: vec![0u8; MAX_RECORD_PLAINTEXT],
        }
    }

    /// Seals `plaintext` into an encrypted Noise transport record.
    ///
    /// Writes a 2-byte big-endian `ct_len` prefix followed by `ct_len` bytes of Noise ciphertext + tag.
    /// Rejects plaintext exceeding `MAX_RECORD_PLAINTEXT` (65,519 bytes).
    pub fn seal_record(&mut self, plaintext: &[u8], out: &mut Vec<u8>) -> Result<(), CryptoError> {
        if plaintext.len() > MAX_RECORD_PLAINTEXT {
            return Err(CryptoError::RecordTooLarge {
                size: plaintext.len(),
                max: MAX_RECORD_PLAINTEXT,
            });
        }

        let ct_len = (plaintext.len() + AEAD_TAG_LEN) as u16;
        let written = self
            .transport
            .write_message(plaintext, &mut self.tx_scratch[..ct_len as usize])?;

        out.reserve(2 + written);
        out.extend_from_slice(&(written as u16).to_be_bytes());
        out.extend_from_slice(&self.tx_scratch[..written]);

        self.tx_records += 1;
        if self.tx_records.is_multiple_of(1 << 20) {
            self.transport.rekey_outgoing();
        }

        Ok(())
    }

    /// Opens an encrypted Noise transport record from `ciphertext` (excluding the 2-byte length prefix).
    ///
    /// Decrypts into `out`. Rejects ciphertext shorter than `AEAD_TAG_LEN` (16 bytes)
    /// or longer than `MAX_RECORD_CIPHERTEXT` (65,535 bytes).
    pub fn open_record(&mut self, ciphertext: &[u8], out: &mut Vec<u8>) -> Result<(), CryptoError> {
        if ciphertext.len() < AEAD_TAG_LEN {
            return Err(CryptoError::RecordTooShort {
                size: ciphertext.len(),
                min: AEAD_TAG_LEN,
            });
        }
        if ciphertext.len() > MAX_RECORD_CIPHERTEXT {
            return Err(CryptoError::RecordTooLarge {
                size: ciphertext.len(),
                max: MAX_RECORD_CIPHERTEXT,
            });
        }

        let pt_len = ciphertext.len() - AEAD_TAG_LEN;
        let read = self
            .transport
            .read_message(ciphertext, &mut self.rx_scratch[..pt_len])?;

        out.reserve(read);
        out.extend_from_slice(&self.rx_scratch[..read]);

        self.rx_records += 1;
        if self.rx_records.is_multiple_of(1 << 20) {
            self.transport.rekey_incoming();
        }

        Ok(())
    }

    /// Returns the count of transmitted records.
    pub fn tx_records(&self) -> u64 {
        self.tx_records
    }

    /// Returns the count of received records.
    pub fn rx_records(&self) -> u64 {
        self.rx_records
    }

    /// Returns a reference to the inner `snow::TransportState`.
    pub fn inner_transport(&self) -> &snow::TransportState {
        &self.transport
    }

    /// Returns a mutable reference to the inner `snow::TransportState`.
    pub fn inner_transport_mut(&mut self) -> &mut snow::TransportState {
        &mut self.transport
    }

    /// Consumes this wrapper and returns the inner `snow::TransportState`.
    pub fn into_inner(self) -> snow::TransportState {
        self.transport
    }
}

impl fmt::Debug for RecordSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecordSession")
            .field("tx_records", &self.tx_records)
            .field("rx_records", &self.rx_records)
            .finish()
    }
}

fn encode_cbor_payload<T: Serialize>(val: &T) -> Result<Vec<u8>, CryptoError> {
    let mut bytes = Vec::new();
    ciborium::into_writer(val, &mut bytes).map_err(|e| CryptoError::Cbor(e.to_string()))?;
    Ok(bytes)
}

fn decode_cbor_payload<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, CryptoError> {
    ciborium::from_reader(bytes).map_err(|e| CryptoError::Cbor(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::IdentityKeyPair;
    use crate::sas::sas_commit;

    #[test]
    fn test_control_handshake_and_record_session_roundtrip() {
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

        let (read_msg2, remote_pub) = dialer.read_msg2(&msg2_buf[..len2]).unwrap();
        assert_eq!(read_msg2, msg2_payload);
        assert_eq!(&remote_pub, listener_id.public_key());

        let msg3_payload = HandshakeMsg3Payload {
            nonce_i,
            pair_nonce: None,
            app_ver: "1.0.0".into(),
            device_class: "mobile".into(),
            display_name: "Test Phone".into(),
            os: None,
            os_version: None,
        };

        let mut msg3_buf = [0u8; 2048];
        let (len3, dialer_outcome) = dialer.write_msg3(&msg3_payload, &mut msg3_buf).unwrap();

        let listener_outcome = listener.read_msg3(&msg3_buf[..len3]).unwrap();

        assert_eq!(
            dialer_outcome.handshake_hash,
            listener_outcome.handshake_hash
        );
        assert_eq!(dialer_outcome.session_id, listener_outcome.session_id);
        assert_eq!(dialer_outcome.sas, listener_outcome.sas);
        assert_eq!(dialer_outcome.remote_static_pub, *listener_id.public_key());
        assert_eq!(listener_outcome.remote_static_pub, *dialer_id.public_key());

        // Test RecordSession
        let mut dialer_rec = dialer_outcome.record_session;
        let mut listener_rec = listener_outcome.record_session;

        let plaintext = b"Hello, encrypted record layer!";
        let mut ct_frame = Vec::new();
        dialer_rec.seal_record(plaintext, &mut ct_frame).unwrap();

        // Check 2-byte prefix
        let ct_len = u16::from_be_bytes(ct_frame[..2].try_into().unwrap()) as usize;
        assert_eq!(ct_len, ct_frame.len() - 2);

        let mut decrypted = Vec::new();
        listener_rec
            .open_record(&ct_frame[2..], &mut decrypted)
            .unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_crypto_backend_info_and_os_version_compat() {
        let info = active_crypto_backend_info();
        assert_eq!(info.resolver, "RingResolver+DefaultFallback");
        assert!(
            info.preferred_cipher == "AES-256-GCM" || info.preferred_cipher == "ChaCha20-Poly1305"
        );

        #[derive(Serialize)]
        struct LegacyMsg2 {
            nonce_r: [u8; 16],
            session_id: [u8; 16],
            app_ver: String,
            device_class: String,
            os: Option<String>,
        }
        let legacy = LegacyMsg2 {
            nonce_r: [1u8; 16],
            session_id: [2u8; 16],
            app_ver: "0.0.1-dev".into(),
            device_class: "desktop".into(),
            os: Some("linux".into()),
        };
        let encoded = encode_cbor_payload(&legacy).unwrap();
        let decoded: HandshakeMsg2Payload = decode_cbor_payload(&encoded).unwrap();
        assert_eq!(decoded.os.as_deref(), Some("linux"));
        assert_eq!(decoded.os_version, None);
    }
}
