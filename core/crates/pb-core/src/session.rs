// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Multi-connection session coordinator and authentication gate.
//!
//! Defined in `docs/ARCHITECTURE.md`.
//! Manages:
//! - Decoupled Transport Role (Dialer/Listener) vs Data Role (Sender/Receiver).
//! - Control handshake with Hello negotiation, Noise XX, and SAS commit-reveal.
//! - QR pairing verification and trust store policy enforcement.
//! - Auxiliary data connection multiplexing over `Noise_NNpsk0` using derived per-connection PSKs.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::future::BoxFuture;
use pb_crypto::identity::{IdentityKeyPair, PeerId};
use pb_crypto::kdf::data_psk;
use pb_crypto::noise::{
    active_crypto_backend_info, control_prologue, data_prologue, ControlDialerHandshake,
    ControlHandshakeOutcome, ControlListenerHandshake, DataDialerHandshake, HandshakeMsg2Payload,
    HandshakeMsg3Payload, JoinPayload, MAX_HANDSHAKE_MSG_LEN,
};
use pb_crypto::qr::{QrNonceRegistry, QrPairingPayload};
use pb_crypto::trust::{PeerRecord, PeerVerificationResult, TrustLevel, TrustStore};
use pb_net::race::ConnectedLink;
use pb_proto::frame::{FrameHeader, FrameType, WireErrorCode};
use pb_proto::hello::{
    negotiate, CipherSuite, Hello, HelloIntent, TransportRole, FEATURE_PAIR_ONLY,
};
use pb_proto::limits::HELLO_LEN;
use pb_proto::messages::{decode_cbor, encode_cbor, CollisionPolicy, Offer, SessionEndPayload};
use pb_storage::journal::Journal;
use pb_storage::scoped::open_storage_provider;
use pb_storage::source::{SourceInput, SourceReader, SourceScanner};
use pb_transfer::pipeline::{
    run_receiver_session_adaptive, run_sender_session_adaptive, ActiveConnsChangedFn,
    DialDataStreamFn, OfferDecision, ReceiverAdaptiveHooks, ReceiverConfig, ReceiverOutcome,
    SenderAdaptiveHooks, SenderConfig, SenderOutcome,
};
use pb_transfer::telemetry::TransferTelemetry;
use pb_transfer::wire::FramedRecordStream;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{broadcast, oneshot, watch};
use tokio_util::sync::CancellationToken;

use crate::limiter::{ActiveSessionGuard, PreAuthLimiter};

use crate::diagnostics::{DiagnosticLevel, DiagnosticsBuffer};
use crate::error::CoreError;
use crate::events::{EngineEvent, PathStat, ProgressTick, SessionState};

/// Timeout for reading the 64-byte pre-handshake Hello packet (§5.7).
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

/// Timeout for completing the entire Noise handshake (§5.7).
pub const WHOLE_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Data role representing either Sender or Receiver (§6.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataRole {
    /// Sender: pushes `OFFER`, manifests, and streaming chunks.
    Sender,
    /// Receiver: evaluates offers, allocates `.part` sinks, and verifies files.
    Receiver,
}

/// Active data channel registry entry for multiplexing secondary data connections (§5.4).
#[derive(Clone)]
pub struct RegisteredSession {
    /// Primary control connection handshake hash (`h`).
    pub handshake_hash: [u8; 32],
    /// Negotiated symmetric cipher suite.
    pub cipher_suite: CipherSuite,
    /// Channel for forwarding authenticated secondary data streams to parent session.
    pub data_stream_tx: tokio::sync::mpsc::Sender<FramedRecordStream<TcpStream>>,
    /// Set of connection indices (`1..=16`) already used by this session.
    pub used_conn_indices: Arc<Mutex<HashSet<u8>>>,
    /// Number of control rejoins performed.
    pub rejoin_count: Arc<Mutex<u32>>,
    /// Channel for forwarding reconnected control stream (§6.12).
    pub rejoin_control_tx: tokio::sync::mpsc::Sender<FramedRecordStream<TcpStream>>,
}

/// Thread-safe registry mapping `session_id` to active sessions waiting for data connections.
#[derive(Clone, Default)]
pub struct ActiveSessionRegistry {
    sessions: Arc<Mutex<HashMap<[u8; 16], RegisteredSession>>>,
}

impl ActiveSessionRegistry {
    /// Creates a new empty registry.
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Registers a session under its 16-byte session ID.
    pub fn register(&self, session_id: [u8; 16], session: RegisteredSession) {
        self.sessions.lock().unwrap().insert(session_id, session);
    }

    /// Looks up a session by its 16-byte session ID.
    pub fn get(&self, session_id: &[u8; 16]) -> Option<RegisteredSession> {
        self.sessions.lock().unwrap().get(session_id).cloned()
    }

    /// Returns true if at least one authenticated session is currently active.
    pub fn has_active_sessions(&self) -> bool {
        !self.sessions.lock().unwrap().is_empty()
    }

    /// Derives PSK for the n-th control rejoin: label = 0x8000_0000 + n (§5.4, §6.12).
    pub fn control_rejoin_psk(
        &self,
        session_id: &[u8; 16],
        n: u32,
    ) -> Option<([u8; 32], CipherSuite)> {
        let guard = self.sessions.lock().unwrap();
        guard.get(session_id).map(|s| {
            let psk = data_psk(&s.handshake_hash, session_id, 0x8000_0000 + n);
            (*psk, s.cipher_suite)
        })
    }

    /// Unregisters a session.
    pub fn remove(&self, session_id: &[u8; 16]) {
        self.sessions.lock().unwrap().remove(session_id);
    }
}

/// RAII drop guard keeping a Listener session registered in `ActiveSessionRegistry` so
/// mid-transfer adaptive `JoinData` connections can authenticate until the session finishes (#21).
struct ActiveSessionRegGuard {
    registry: Arc<ActiveSessionRegistry>,
    session_id: [u8; 16],
}

impl Drop for ActiveSessionRegGuard {
    fn drop(&mut self) {
        self.registry.remove(&self.session_id);
    }
}

fn to_transfer_link_class(class: pb_net::scoring::LinkClass) -> pb_transfer::LinkClass {
    match class {
        pb_net::scoring::LinkClass::ThunderboltOrUsb4 => pb_transfer::LinkClass::ThunderboltOrUsb4,
        pb_net::scoring::LinkClass::WiredEthernet2_5GPlus => {
            pb_transfer::LinkClass::WiredEthernet2_5GPlus
        }
        pb_net::scoring::LinkClass::WiredEthernet1G => pb_transfer::LinkClass::WiredEthernet1G,
        pb_net::scoring::LinkClass::UsbTether => pb_transfer::LinkClass::UsbTether,
        pb_net::scoring::LinkClass::WifiDirectOrP2p => pb_transfer::LinkClass::WifiDirectOrP2p,
        pb_net::scoring::LinkClass::Wifi5or6GHz => pb_transfer::LinkClass::Wifi5or6GHz,
        pb_net::scoring::LinkClass::Wifi2_4GHzOrFastEthernet => {
            pb_transfer::LinkClass::Wifi2_4GHzOrFastEthernet
        }
    }
}

/// Applies normative TCP options (`TCP_NODELAY`, keepalive, and Linux/Android `TCP_USER_TIMEOUT`)
/// to any dialed or accepted socket while deliberately preserving OS TCP receive/send-window
/// autotuning (`SO_SNDBUF`/`SO_RCVBUF` left unset per `docs/ARCHITECTURE.md`#22).
pub(crate) fn tune_tcp_stream(stream: &TcpStream) {
    let _ = stream.set_nodelay(true);
    let sock = socket2::SockRef::from(stream);
    let keepalive = socket2::TcpKeepalive::new()
        .with_time(Duration::from_secs(5))
        .with_interval(Duration::from_secs(2));
    #[cfg(not(any(target_os = "openbsd", target_os = "windows")))]
    let keepalive = keepalive.with_retries(3);
    let _ = sock.set_tcp_keepalive(&keepalive);
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let _ = sock.set_tcp_user_timeout(Some(Duration::from_secs(10)));
    }
}

/// Dials a single auxiliary TCP data connection and binds it to an active session via `Noise_NNpsk0` (§5.4).
async fn dial_one_data_stream(
    remote_addr: std::net::SocketAddr,
    session_id: [u8; 16],
    handshake_hash: [u8; 32],
    negotiated_suite: CipherSuite,
    conn_index: u8,
    max_attempts: u32,
) -> Result<FramedRecordStream<TcpStream>, CoreError> {
    let dialer_h = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: pb_crypto::local_cipher_caps(),
        feature_bits: 0,
        intent: HelloIntent::JoinData,
        sas_commit: [0u8; 32],
        hint: session_id,
    };

    let mut joined = None;
    let mut last_err = None;
    for attempt in 0..max_attempts.max(1) {
        if attempt > 0 {
            // Progressive backoff eliminates 250 ms tail stalls when concurrent JoinData
            // streams briefly race listener session registration (#22).
            let backoff_ms = match attempt {
                1 => 20,
                2 => 50,
                3 => 100,
                _ => 250,
            };
            tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
        }
        let mut s =
            match tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(remote_addr))
                .await
            {
                Ok(Ok(s)) => {
                    tune_tcp_stream(&s);
                    s
                }
                Ok(Err(e)) => {
                    last_err = Some(CoreError::Connection(e.to_string()));
                    continue;
                }
                Err(_) => {
                    last_err = Some(CoreError::Connection("JoinData connect timeout".into()));
                    continue;
                }
            };
        if let Err(e) = write_hello(&mut s, &dialer_h).await {
            last_err = Some(e);
            continue;
        }
        match read_hello(&mut s, HELLO_TIMEOUT).await {
            Ok(lh) => {
                joined = Some((s, lh));
                break;
            }
            Err(e) => {
                last_err = Some(e);
                continue;
            }
        }
    }

    let (mut d_stream, listener_h) = match joined {
        Some(pair) => pair,
        None => {
            return Err(last_err.unwrap_or_else(|| {
                CoreError::Connection(format!("Failed to join data stream {conn_index}"))
            }));
        }
    };
    if listener_h.intent != HelloIntent::JoinData || listener_h.hint != session_id {
        return Err(CoreError::Handshake("Invalid data listener Hello".into()));
    }

    let dt_prologue = data_prologue(&dialer_h.encode(), &listener_h.encode());
    let psk = data_psk(&handshake_hash, &session_id, conn_index as u32);
    let mut d_handshake = DataDialerHandshake::new(negotiated_suite, &psk, &dt_prologue)?;

    let join = JoinPayload {
        conn_index,
        path_hint: "tcp".to_string(),
    };
    let mut msg1_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
    let len1 = d_handshake.write_msg1(&join, &mut msg1_buf)?;
    write_handshake_msg(&mut d_stream, &msg1_buf[..len1]).await?;

    let msg2_bytes = read_handshake_msg(&mut d_stream, WHOLE_HANDSHAKE_TIMEOUT).await?;
    let (ack, rec_session) = d_handshake.read_msg2(&msg2_bytes)?;
    if !ack.ok {
        return Err(CoreError::Handshake(
            "Data join rejected by listener".into(),
        ));
    }

    Ok(FramedRecordStream::new(d_stream, rec_session))
}

/// Reads a length-prefixed Noise handshake message (u16 BE prefix, <= 2 KiB).
pub async fn read_handshake_msg<S: AsyncRead + Unpin>(
    stream: &mut S,
    timeout_duration: Duration,
) -> Result<Vec<u8>, CoreError> {
    tokio::time::timeout(timeout_duration, async {
        let len = stream.read_u16().await.map_err(|e| {
            CoreError::Handshake(format!("Failed to read handshake length prefix: {e}"))
        })? as usize;
        if len > MAX_HANDSHAKE_MSG_LEN {
            return Err(CoreError::Handshake(format!(
                "Handshake message exceeds maximum size: {} > {}",
                len, MAX_HANDSHAKE_MSG_LEN
            )));
        }
        let mut buf = vec![0u8; len];
        stream
            .read_exact(&mut buf)
            .await
            .map_err(|e| CoreError::Handshake(format!("Failed to read handshake payload: {e}")))?;
        Ok(buf)
    })
    .await
    .map_err(|_| CoreError::Handshake("Handshake message timed out".into()))?
}

/// Writes a length-prefixed Noise handshake message (u16 BE prefix, <= 2 KiB).
pub async fn write_handshake_msg<S: AsyncWrite + Unpin>(
    stream: &mut S,
    msg: &[u8],
) -> Result<(), CoreError> {
    if msg.len() > MAX_HANDSHAKE_MSG_LEN {
        return Err(CoreError::Handshake(format!(
            "Handshake message exceeds limit: {} > {}",
            msg.len(),
            MAX_HANDSHAKE_MSG_LEN
        )));
    }
    // Coalesce 2-byte BE length prefix and handshake payload into one write to avoid
    // Nagle / delayed-ACK interaction on small handshake frames (#22).
    let mut framed = Vec::with_capacity(2 + msg.len());
    framed.extend_from_slice(&(msg.len() as u16).to_be_bytes());
    framed.extend_from_slice(msg);
    stream
        .write_all(&framed)
        .await
        .map_err(|e| CoreError::Handshake(format!("Failed to write handshake message: {e}")))?;
    stream
        .flush()
        .await
        .map_err(|e| CoreError::Handshake(format!("Failed to flush handshake payload: {e}")))?;
    Ok(())
}

/// Reads a fixed 64-byte pre-handshake `Hello` packet with timeout.
pub async fn read_hello<S: AsyncRead + Unpin>(
    stream: &mut S,
    timeout_duration: Duration,
) -> Result<Hello, CoreError> {
    tokio::time::timeout(timeout_duration, async {
        let mut buf = [0u8; HELLO_LEN];
        stream
            .read_exact(&mut buf)
            .await
            .map_err(|e| CoreError::Handshake(format!("Failed to read Hello: {e}")))?;
        Hello::decode(&buf).map_err(|e| CoreError::Wire {
            code: WireErrorCode::Protocol,
            message: format!("Invalid Hello packet: {e}"),
            retryable: false,
        })
    })
    .await
    .map_err(|_| CoreError::Handshake("Hello packet timed out".into()))?
}

/// Writes a fixed 64-byte pre-handshake `Hello` packet.
pub async fn write_hello<S: AsyncWrite + Unpin>(
    stream: &mut S,
    hello: &Hello,
) -> Result<(), CoreError> {
    let bytes = hello.encode();
    stream
        .write_all(&bytes)
        .await
        .map_err(|e| CoreError::Handshake(format!("Failed to write Hello: {e}")))?;
    stream
        .flush()
        .await
        .map_err(|e| CoreError::Handshake(format!("Failed to flush Hello: {e}")))?;
    Ok(())
}

/// Detects a coarse, privacy-safe local OS version string (no build numbers or serials).
#[must_use]
pub fn detect_coarse_os_version() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(content) = std::fs::read_to_string("/etc/os-release") {
            let mut name: Option<String> = None;
            let mut version_id: Option<String> = None;
            for line in content.lines() {
                if let Some(rest) = line.strip_prefix("NAME=") {
                    name = Some(rest.trim_matches('"').to_string());
                } else if let Some(rest) = line.strip_prefix("VERSION_ID=") {
                    version_id = Some(rest.trim_matches('"').to_string());
                }
            }
            match (name, version_id) {
                (Some(n), Some(v)) if !n.is_empty() && !v.is_empty() => {
                    return Some(format!("{n} {v}"));
                }
                (Some(n), _) if !n.is_empty() => return Some(n),
                _ => {}
            }
        }
        Some("Linux".to_string())
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
        {
            if out.status.success() {
                let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if let Some(major) = raw.split('.').next().filter(|s| !s.is_empty()) {
                    return Some(format!("macOS {major}"));
                }
            }
        }
        Some("macOS".to_string())
    }
    #[cfg(target_os = "windows")]
    {
        Some("Windows".to_string())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

/// Performs the initiator (dialer) side of the Noise XX control handshake (§5.3).
#[allow(clippy::too_many_arguments)]
pub async fn run_dialer_control_handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    identity: &IdentityKeyPair,
    dialer_hello: &Hello,
    listener_hello: &Hello,
    display_name: &str,
    device_class: &str,
    nonce_i: [u8; 16],
    pair_nonce: Option<[u8; 16]>,
) -> Result<ControlHandshakeOutcome, CoreError> {
    let os_ver = detect_coarse_os_version();
    run_dialer_control_handshake_with_os(
        stream,
        identity,
        dialer_hello,
        listener_hello,
        display_name,
        device_class,
        os_ver.as_deref(),
        nonce_i,
        pair_nonce,
    )
    .await
}

/// Performs the initiator (dialer) side of the Noise XX control handshake with an explicit coarse OS version.
#[allow(clippy::too_many_arguments)]
pub async fn run_dialer_control_handshake_with_os<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    identity: &IdentityKeyPair,
    dialer_hello: &Hello,
    listener_hello: &Hello,
    display_name: &str,
    device_class: &str,
    os_version: Option<&str>,
    nonce_i: [u8; 16],
    pair_nonce: Option<[u8; 16]>,
) -> Result<ControlHandshakeOutcome, CoreError> {
    let negotiated = negotiate(dialer_hello, listener_hello)?;
    let prologue = control_prologue(&dialer_hello.encode(), &listener_hello.encode());
    let mut handshake =
        ControlDialerHandshake::new(&identity.static_sk, negotiated.cipher_suite, &prologue)?;

    // Msg1: e ->
    let mut msg1_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
    let len1 = handshake.write_msg1(&mut msg1_buf)?;
    write_handshake_msg(stream, &msg1_buf[..len1]).await?;

    // Msg2: <- e, ee, s, es + payload
    let msg2_bytes = read_handshake_msg(stream, WHOLE_HANDSHAKE_TIMEOUT).await?;
    let (_msg2_payload, _remote_static_pub) = handshake.read_msg2(&msg2_bytes)?;

    // Msg3: s, se + payload ->
    let msg3_payload = HandshakeMsg3Payload {
        nonce_i,
        pair_nonce,
        app_ver: env!("CARGO_PKG_VERSION").to_string(),
        device_class: device_class.to_string(),
        display_name: display_name.to_string(),
        os: Some(std::env::consts::OS.to_string()),
        os_version: os_version.map(ToString::to_string),
    };
    let mut msg3_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
    let (len3, outcome) = handshake.write_msg3(&msg3_payload, &mut msg3_buf)?;
    write_handshake_msg(stream, &msg3_buf[..len3]).await?;

    Ok(outcome)
}

/// Performs the responder (listener) side of the Noise XX control handshake (§5.3).
pub async fn run_listener_control_handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    identity: &IdentityKeyPair,
    dialer_hello: &Hello,
    listener_hello: &Hello,
    device_class: &str,
) -> Result<(ControlHandshakeOutcome, Duration), CoreError> {
    let os_ver = detect_coarse_os_version();
    run_listener_control_handshake_with_os(
        stream,
        identity,
        dialer_hello,
        listener_hello,
        device_class,
        os_ver.as_deref(),
        None,
    )
    .await
}

/// Performs the responder (listener) side of the Noise XX control handshake with an explicit coarse OS version.
pub async fn run_listener_control_handshake_with_os<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    identity: &IdentityKeyPair,
    dialer_hello: &Hello,
    listener_hello: &Hello,
    device_class: &str,
    os_version: Option<&str>,
    display_name: Option<&str>,
) -> Result<(ControlHandshakeOutcome, Duration), CoreError> {
    let negotiated = negotiate(dialer_hello, listener_hello)?;
    let prologue = control_prologue(&dialer_hello.encode(), &listener_hello.encode());
    let mut handshake = ControlListenerHandshake::new(
        &identity.static_sk,
        negotiated.cipher_suite,
        &prologue,
        dialer_hello.sas_commit,
    )?;

    // Msg1: <- e
    let msg1_bytes = read_handshake_msg(stream, WHOLE_HANDSHAKE_TIMEOUT).await?;
    handshake.read_msg1(&msg1_bytes)?;

    // Msg2: e, ee, s, es + payload ->
    let nonce_r: [u8; 16] = rand::random();
    let session_id: [u8; 16] = rand::random();
    let msg2_payload = HandshakeMsg2Payload {
        nonce_r,
        session_id,
        app_ver: env!("CARGO_PKG_VERSION").to_string(),
        device_class: device_class.to_string(),
        os: Some(std::env::consts::OS.to_string()),
        os_version: os_version.map(ToString::to_string),
        display_name: display_name
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string),
    };
    let mut msg2_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
    let len2 = handshake.write_msg2(&msg2_payload, &mut msg2_buf)?;
    let rtt_start = Instant::now();
    write_handshake_msg(stream, &msg2_buf[..len2]).await?;

    // Msg3: <- s, se + payload
    let msg3_bytes = read_handshake_msg(stream, WHOLE_HANDSHAKE_TIMEOUT).await?;
    let measured_rtt = rtt_start.elapsed();
    let outcome = handshake.read_msg3(&msg3_bytes)?;

    Ok((outcome, measured_rtt))
}

/// Cache of recently accepted offers for auto-resume without re-prompting (§6.12).
pub type RecentOffersCache = Arc<Mutex<HashMap<(PeerId, [u8; 16]), Instant>>>;

/// Shared per-session active path telemetry `(LinkClass, rtt_ms, connections)`.
pub type SessionPathStatsMap = Arc<Mutex<HashMap<u32, (pb_net::scoring::LinkClass, u16, u8)>>>;

/// Shared per-session final `(files_total, bytes_total)` snapshot.
pub type SessionTotalsMap = Arc<Mutex<HashMap<u32, (u32, u64)>>>;

/// Rich per-session cryptographic, peer, and transfer telemetry snapshot (#19, #23b, #24b).
#[derive(Clone, Debug, Default)]
pub struct SessionTelemetryMeta {
    /// Coarse remote OS version from encrypted Noise XX handshake.
    pub peer_os_version: Option<String>,
    /// Remote application version from encrypted Noise XX handshake.
    pub peer_app_version: Option<String>,
    /// Negotiated Noise cipher suite ("AES-256-GCM" or "ChaCha20-Poly1305").
    pub cipher_suite: Option<String>,
    /// Active Snow crypto resolver stack.
    pub crypto_resolver: Option<String>,
    /// Whether Zstd compression was applied on at least one chunk/block.
    pub zstd_used: Option<bool>,
    /// Actual payload bytes transferred on the wire.
    pub wire_bytes: Option<u64>,
    /// Peak concurrent data streams used.
    pub streams_peak: Option<u8>,
    /// Number of hash retries (`SEGMENT_NACK`).
    pub hash_retries: Option<u32>,
    /// Logical bytes restored from existing partial files on resume.
    pub resumed_bytes: Option<u64>,
    /// Per-stage bottleneck attribution summary (#41c / B2).
    pub stage_attribution: Option<pb_transfer::StageAttributionSummary>,
    /// Kernel TCP socket telemetry summary on Linux/Android (#41c / B3).
    pub tcp_stats: Option<pb_net::tcp_info::TcpSocketStats>,
    /// Number of symlinks skipped during source scanning (#41e / D5).
    pub skipped_symlinks: Option<u64>,
}

/// Shared per-session rich telemetry metadata map.
pub type SessionTelemetryMetaMap = Arc<Mutex<HashMap<u32, SessionTelemetryMeta>>>;

/// Context passed to session executor containing engine shared components.
pub struct SessionContext {
    /// Local session identifier.
    pub session_handle: u32,
    /// Shared current session lifecycle state.
    pub session_state: Arc<Mutex<SessionState>>,
    /// Local device identity.
    pub identity: Arc<IdentityKeyPair>,
    /// Persistent trust store.
    pub trust_store: Arc<Mutex<TrustStore>>,
    /// Single-use QR nonce registry.
    pub qr_registry: Arc<Mutex<QrNonceRegistry>>,
    /// Active session registry for data connection binding.
    pub active_registry: Arc<ActiveSessionRegistry>,
    /// Pre-auth and incoming session admission limiter (§5.7).
    pub limiter: Arc<PreAuthLimiter>,
    /// In-memory diagnostic ring buffer.
    pub diagnostics: Arc<DiagnosticsBuffer>,
    /// Global blocked public keys (10-minute SAS rejection penalty §5.5).
    pub blocked_keys: Arc<Mutex<HashMap<[u8; 32], Instant>>>,
    /// Event broadcast channel.
    pub event_tx: broadcast::Sender<EngineEvent>,
    /// Progress watch channel for immediate final-tick publication on sub-100 ms transfers.
    pub progress_tx: watch::Sender<Option<ProgressTick>>,
    /// Telemetry counter instance.
    pub telemetry: Arc<TransferTelemetry>,
    /// Session cancellation token.
    pub cancel_token: CancellationToken,
    /// Channel for caller SAS confirmation response.
    pub sas_rx: Option<oneshot::Receiver<bool>>,
    /// Channel for caller Offer response.
    pub offer_rx: Option<oneshot::Receiver<OfferDecision>>,
    /// Cache of recently accepted offers for auto-resume without re-prompting (§6.12).
    pub recent_accepted_offers: RecentOffersCache,
    /// Disk sync durability policy.
    pub durability: pb_storage::sink::DurabilityMode,
    /// Local device class string sent in Noise XX handshake payloads.
    pub local_device_class: String,
    /// Optional coarse local OS version sent in encrypted Noise XX handshake payloads.
    pub local_os_version: Option<String>,
    /// Shared per-session active path telemetry `(LinkClass, rtt_ms, connections)`.
    pub session_path_stats: SessionPathStatsMap,
    /// Shared per-session verified remote peer `device_class` from Noise XX handshake.
    pub session_peer_device_class: Arc<Mutex<HashMap<u32, String>>>,
    /// Shared per-session verified remote peer `os` from Noise XX handshake.
    pub session_peer_device_os: Arc<Mutex<HashMap<u32, String>>>,
    /// Shared per-session final `(files_total, bytes_total)` snapshot.
    pub session_totals: SessionTotalsMap,
    /// Shared per-session rich crypto & transfer telemetry metadata.
    pub session_telemetry_meta: SessionTelemetryMetaMap,
    /// Live incoming visibility gate (`Everyone`, `TrustedOnly`, `Hidden`).
    pub incoming_visibility: Arc<Mutex<crate::engine::IncomingVisibility>>,
    /// Private staging directory for ephemeral clipboard transfers.
    pub clipboard_pending_dir: PathBuf,
}

impl SessionContext {
    /// Updates the session lifecycle state in the shared handle and sends a `SessionStateChanged` event.
    pub fn set_state(&self, state: SessionState, detail: Option<String>) {
        *self.session_state.lock().unwrap() = state;
        let _ = self.event_tx.send(EngineEvent::SessionStateChanged {
            session: self.session_handle,
            state,
            detail,
        });
    }
}

/// Returns true if a clipboard offer should stage in the internal ephemeral cache
/// (Quick Text `.pbnote.txt` or a single clipboard image). Non-image clipboard files
/// and multi-file drops route directly to the user's download folder (zero-copy).
fn is_ephemeral_clipboard_cache_offer(is_clipboard: bool, root_names: &[String]) -> bool {
    if !is_clipboard || root_names.len() != 1 {
        return false;
    }
    let lower = root_names[0].to_ascii_lowercase();
    if lower.ends_with(".pbnote.txt") || lower.ends_with(".txt") {
        return true;
    }
    matches!(
        lower.rsplit('.').next(),
        Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "heic" | "heif")
    )
}

/// Coordinates and executes a full transfer session with decoupled transport and data roles (§6.6).
#[allow(clippy::too_many_arguments)]
pub async fn execute_session(
    mut ctx: SessionContext,
    transport_role: TransportRole,
    data_role: DataRole,
    num_data_conns: usize,
    mut primary_link: ConnectedLink,
    local_hello: Hello,
    nonce_i: Option<[u8; 16]>,
    qr_payload: Option<QrPairingPayload>,
    source_inputs: Vec<SourceInput>,
    default_dest_dir: PathBuf,
    default_collision_policy: CollisionPolicy,
    display_name: String,
    explicit_offer_id: Option<[u8; 16]>,
    is_clipboard_send: bool,
) -> Result<(), CoreError> {
    let session_handle = ctx.session_handle;

    // Wire up telemetry callback so transfer pipeline state transitions automatically update core SessionState
    let ctx_state = Arc::clone(&ctx.session_state);
    let event_tx = ctx.event_tx.clone();
    ctx.telemetry.set_state_callback(Arc::new(
        move |transfer_state: pb_transfer::SessionState| {
            let core_state = match transfer_state {
                pb_transfer::SessionState::Connect => SessionState::Connecting,
                pb_transfer::SessionState::Handshake => SessionState::Handshaking,
                pb_transfer::SessionState::Offer => SessionState::WaitingForAccept,
                pb_transfer::SessionState::Manifest => SessionState::Manifest,
                pb_transfer::SessionState::Stream => SessionState::Streaming,
                pb_transfer::SessionState::Verify => SessionState::Verifying,
                pb_transfer::SessionState::Finish => SessionState::Completed,
                pb_transfer::SessionState::Reconnecting => SessionState::Reconnecting,
                pb_transfer::SessionState::Paused => SessionState::Paused,
                pb_transfer::SessionState::Cancelled => SessionState::Cancelled,
                pb_transfer::SessionState::Failed => SessionState::Failed,
                _ => return,
            };
            *ctx_state.lock().unwrap() = core_state;
            let _ = event_tx.send(EngineEvent::SessionStateChanged {
                session: session_handle,
                state: core_state,
                detail: None,
            });
        },
    ));

    ctx.set_state(
        SessionState::Handshaking,
        Some(format!(
            "Handshaking as {:?}/{:?}",
            transport_role, data_role
        )),
    );
    ctx.diagnostics.record(
        DiagnosticLevel::Info,
        Some(session_handle),
        format!(
            "Session starting: transport={:?}, data={:?}",
            transport_role, data_role
        ),
        None,
    );

    let detected_link_info = pb_net::scoring::probe_link_info_for_addrs(
        primary_link.stream.local_addr().ok(),
        &[primary_link.candidate.remote_addr],
    );
    let detected_link_class = detected_link_info.class;
    ctx.diagnostics.record(
        DiagnosticLevel::Info,
        Some(session_handle),
        "link_speed_detected",
        Some(format!(
            "class={:?} loopback={} phys_bps={} est_goodput_Bps={}",
            detected_link_info.class,
            detected_link_info.is_loopback,
            detected_link_info
                .physical_speed_bps
                .map_or_else(|| "unknown".to_string(), |v| v.to_string()),
            detected_link_info.estimated_goodput_bytes_per_sec(),
        )),
    );

    // 1. Run Noise XX Control Handshake
    let (outcome, measured_rtt) = match transport_role {
        TransportRole::Dialer => {
            let n_i = nonce_i.unwrap_or_else(rand::random);
            let pair_nonce = qr_payload.as_ref().map(|q| q.pair_nonce);
            let out = run_dialer_control_handshake_with_os(
                &mut primary_link.stream,
                &ctx.identity,
                &local_hello,
                &primary_link.peer_hello,
                &display_name,
                &ctx.local_device_class,
                ctx.local_os_version.as_deref(),
                n_i,
                pair_nonce,
            )
            .await?;
            (out, primary_link.rtt)
        }
        TransportRole::Listener => {
            let dialer_hello = primary_link.peer_hello;
            run_listener_control_handshake_with_os(
                &mut primary_link.stream,
                &ctx.identity,
                &dialer_hello,
                &local_hello,
                &ctx.local_device_class,
                ctx.local_os_version.as_deref(),
                Some(&display_name),
            )
            .await?
        }
    };

    let measured_rtt_ms = measured_rtt.as_millis().clamp(1, u16::MAX as u128) as u16;
    let remote_device_class = match transport_role {
        TransportRole::Dialer => outcome.msg2.device_class.clone(),
        TransportRole::Listener => outcome.msg3.device_class.clone(),
    };
    {
        let mut dc_map = ctx.session_peer_device_class.lock().unwrap();
        if dc_map.len() >= 64 {
            if let Some(&oldest_key) = dc_map.keys().min() {
                dc_map.remove(&oldest_key);
            }
        }
        if !remote_device_class.is_empty() {
            dc_map.insert(session_handle, remote_device_class.clone());
        }
    }
    let remote_device_os = match transport_role {
        TransportRole::Dialer => outcome.msg2.os.clone(),
        TransportRole::Listener => outcome.msg3.os.clone(),
    };
    if let Some(os) = remote_device_os.filter(|s| !s.is_empty()) {
        let mut os_map = ctx.session_peer_device_os.lock().unwrap();
        if os_map.len() >= 64 {
            if let Some(&oldest_key) = os_map.keys().min() {
                os_map.remove(&oldest_key);
            }
        }
        os_map.insert(session_handle, os);
    }
    ctx.session_path_stats
        .lock()
        .unwrap()
        .insert(session_handle, (detected_link_class, measured_rtt_ms, 1));

    let remote_static_pub = outcome.remote_static_pub;
    let remote_peer_id = PeerId::from_public_key(&remote_static_pub);
    let session_id = outcome.session_id;
    let peer_name = match transport_role {
        TransportRole::Listener => outcome.msg3.display_name.clone(),
        TransportRole::Dialer => outcome
            .msg2
            .display_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                ctx.trust_store
                    .lock()
                    .unwrap()
                    .get(&remote_peer_id)
                    .map(|r| r.last_display_name.clone())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| primary_link.candidate.remote_addr.ip().to_string())
            }),
    };
    let negotiated_suite = primary_link.negotiated.cipher_suite;
    let handshake_hash = outcome.handshake_hash;
    let (remote_os_version, remote_app_version) = match transport_role {
        TransportRole::Dialer => (
            outcome.msg2.os_version.clone(),
            Some(outcome.msg2.app_ver.clone()),
        ),
        TransportRole::Listener => (
            outcome.msg3.os_version.clone(),
            Some(outcome.msg3.app_ver.clone()),
        ),
    };
    let cipher_suite_label = match negotiated_suite {
        CipherSuite::Aes256Gcm => "AES-256-GCM".to_string(),
        CipherSuite::ChaCha20Poly1305 => "ChaCha20-Poly1305".to_string(),
    };
    let crypto_resolver_label = active_crypto_backend_info().resolver.to_string();
    {
        let mut meta_map = ctx.session_telemetry_meta.lock().unwrap();
        if meta_map.len() >= 64 {
            if let Some(&oldest_key) = meta_map.keys().min() {
                meta_map.remove(&oldest_key);
            }
        }
        meta_map.insert(
            session_handle,
            SessionTelemetryMeta {
                peer_os_version: remote_os_version.filter(|s| !s.is_empty()),
                peer_app_version: remote_app_version.filter(|s| !s.is_empty()),
                cipher_suite: Some(cipher_suite_label),
                crypto_resolver: Some(crypto_resolver_label),
                ..SessionTelemetryMeta::default()
            },
        );
    }
    let transfer_link_class = to_transfer_link_class(detected_link_class);
    // `num_data_conns == 0` enables live AdaptiveParallelismController (§7.3, #21);
    // explicit `1..=16` keeps deterministic fixed parallelism for tests and CLI benchmarks.
    let (initial_data_conns, max_data_conns) = if num_data_conns == 0 {
        (
            transfer_link_class.initial_connections() as usize,
            transfer_link_class.max_connections() as usize,
        )
    } else {
        let fixed = num_data_conns.clamp(1, 16);
        (fixed, fixed)
    };

    // Pre-register active session for Listener with RAII cleanup so mid-transfer adaptive
    // JoinData streams can bind at any point during the session (§5.4, #21).
    let (data_tx, mut data_rx) = tokio::sync::mpsc::channel::<FramedRecordStream<TcpStream>>(16);
    let (rejoin_tx, _rejoin_rx) = tokio::sync::mpsc::channel::<FramedRecordStream<TcpStream>>(2);
    let used_indices = Arc::new(Mutex::new(HashSet::new()));
    let rejoin_count = Arc::new(Mutex::new(0));

    let _active_reg_guard = if transport_role == TransportRole::Listener {
        ctx.active_registry.register(
            session_id,
            RegisteredSession {
                handshake_hash,
                cipher_suite: negotiated_suite,
                data_stream_tx: data_tx,
                used_conn_indices: used_indices,
                rejoin_count,
                rejoin_control_tx: rejoin_tx,
            },
        );
        Some(ActiveSessionRegGuard {
            registry: Arc::clone(&ctx.active_registry),
            session_id,
        })
    } else {
        None
    };

    // 2. Check blocked keys (10-minute penalty §5.5)
    {
        let mut blocked = ctx.blocked_keys.lock().unwrap();
        if let Some(&expires) = blocked.get(&remote_static_pub) {
            if Instant::now() < expires {
                let _ = ctx.event_tx.send(EngineEvent::Error {
                    session: Some(session_handle),
                    code: WireErrorCode::Auth,
                    retryable: false,
                    message: "Remote peer static key is blocked".to_string(),
                });
                return Err(CoreError::Auth(
                    "Peer static key is blocked for 10 minutes".into(),
                ));
            } else {
                blocked.remove(&remote_static_pub);
            }
        }
    }

    // 3. Authentication Gate (§5.5, §5.6)
    let mut skip_sas = false;

    // Case A: QR key-pinned authentication (authenticates this session; explicit pairing promotes to Trusted)
    if let Some(ref qr) = qr_payload {
        if qr.verify_responder_key(&remote_static_pub) {
            skip_sas = true;
        } else {
            return Err(CoreError::Auth("QR host key hash mismatch".into()));
        }
    } else if let (TransportRole::Listener, Some(pair_nonce)) =
        (transport_role, outcome.msg3.pair_nonce)
    {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        if ctx
            .qr_registry
            .lock()
            .unwrap()
            .verify_and_consume(&pair_nonce, now)
            .is_ok()
        {
            skip_sas = true;
        }
    }

    // Case B: Existing TrustStore evaluation
    let verification = ctx.trust_store.lock().unwrap().check_peer(
        &remote_peer_id,
        &remote_static_pub,
        Some(&peer_name),
    );

    let key_changed_warning = match verification {
        PeerVerificationResult::Known(level) => {
            if level == TrustLevel::Blocked {
                return Err(CoreError::Auth(
                    "Peer is blocked; connection rejected".into(),
                ));
            }
            if level == TrustLevel::Verified || level == TrustLevel::Trusted {
                skip_sas = true;
            }
            // Sync live display name and last_seen for already-paired peers that renamed themselves.
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let mut store = ctx.trust_store.lock().unwrap();
            if let Some(rec) = store.get_mut(&remote_peer_id) {
                rec.last_seen = now;
                if !peer_name.trim().is_empty() && rec.last_display_name != peer_name {
                    rec.last_display_name = peer_name.clone();
                }
            }
            false
        }
        PeerVerificationResult::KeyChanged { .. } => true,
        PeerVerificationResult::Unknown => false,
    };

    // Enforce IncomingVisibility gate on Listener before any SAS/Offer UI fires
    if transport_role == TransportRole::Listener {
        let vis = *ctx.incoming_visibility.lock().unwrap();
        let is_trusted_peer = matches!(
            verification,
            PeerVerificationResult::Known(TrustLevel::Trusted)
        );
        let qr_authorized =
            (skip_sas && qr_payload.is_some()) || (outcome.msg3.pair_nonce.is_some() && skip_sas);
        match vis {
            crate::engine::IncomingVisibility::Hidden => {
                return Err(CoreError::Auth(
                    "Device visibility is Hidden; incoming connection rejected".into(),
                ));
            }
            crate::engine::IncomingVisibility::TrustedOnly => {
                if !is_trusted_peer && !qr_authorized {
                    return Err(CoreError::Auth(
                        "Device visibility is Trusted Only; untrusted peer rejected".into(),
                    ));
                }
            }
            crate::engine::IncomingVisibility::Everyone => {}
        }
    }

    // Case C: Manual SAS comparison required
    if !skip_sas {
        ctx.set_state(SessionState::WaitingForSas, None);
        let _ = ctx.event_tx.send(EngineEvent::SasReady {
            session: session_handle,
            peer_id: remote_peer_id,
            peer_name: peer_name.clone(),
            digits: outcome.sas.digits_str(),
            words: outcome.sas.words().join(" "),
            key_changed_warning,
        });

        let rx = ctx
            .sas_rx
            .take()
            .ok_or_else(|| CoreError::InvalidState("Missing SAS receiver channel".into()))?;

        let peer_disconnected = async {
            let mut peek_buf = [0u8; 1];
            match primary_link.stream.peek(&mut peek_buf).await {
                Ok(0) | Err(_) => true,
                Ok(_) => {
                    // Peer sent encrypted application bytes (e.g. already trusted us and sent Offer);
                    // stop peeking and wait for the local SAS decision.
                    std::future::pending::<bool>().await
                }
            }
        };

        let sas_decision = tokio::select! {
            res = tokio::time::timeout(Duration::from_secs(120), rx) => Some(res),
            _ = peer_disconnected => None,
        };

        let Some(sas_res) = sas_decision else {
            if transport_role == TransportRole::Dialer {
                return Err(CoreError::Auth(
                    "Connection closed by remote device before verification".into(),
                ));
            }
            return Err(CoreError::Cancelled);
        };

        match sas_res {
            Ok(Ok(true)) => {
                // One-off SAS confirmation authenticates this session only; explicit pairing
                // (`is_pair_only`) is required to add a peer to the persistent TrustStore.
                // Existing same-name peers are never evicted automatically.
            }
            _ => {
                // Rejected, timed out, or channel dropped: block key for 10 minutes (§5.5)
                ctx.blocked_keys
                    .lock()
                    .unwrap()
                    .insert(remote_static_pub, Instant::now() + Duration::from_secs(600));
                let _ = ctx.event_tx.send(EngineEvent::Error {
                    session: Some(session_handle),
                    code: WireErrorCode::Auth,
                    retryable: false,
                    message: "User rejected or timed out SAS verification".into(),
                });
                ctx.set_state(
                    SessionState::Failed,
                    Some("SAS rejected or timed out".into()),
                );
                return Err(CoreError::Wire {
                    code: WireErrorCode::Auth,
                    message: "User rejected or timed out SAS verification".into(),
                    retryable: false,
                });
            }
        }
    }

    let mut control_stream = FramedRecordStream::new(primary_link.stream, outcome.record_session);

    let is_pair_only = ((local_hello.feature_bits & FEATURE_PAIR_ONLY) != 0)
        || ((primary_link.peer_hello.feature_bits & FEATURE_PAIR_ONLY) != 0);
    if is_pair_only {
        let end_payload = encode_cbor(&SessionEndPayload {
            files_transferred: 0,
            bytes_transferred: 0,
            failures: 0,
        })?;
        let end_hdr = FrameHeader {
            ty: FrameType::SessionEnd,
            flags: pb_proto::FrameFlags(0),
            unit_id: 0,
            offset: 0,
            len: end_payload.len() as u32,
        };
        control_stream.send_frame(&end_hdr, &end_payload).await?;

        let peer_frame =
            tokio::time::timeout(Duration::from_secs(125), control_stream.recv_frame())
                .await
                .map_err(|_| {
                    CoreError::Auth("Timed out waiting for remote pairing confirmation".into())
                })??;

        match peer_frame {
            Some((hdr, body)) if hdr.ty == FrameType::SessionEnd => {
                let _ = decode_cbor::<SessionEndPayload>(&body)?;
            }
            _ => {
                return Err(CoreError::Auth(
                    "Remote peer cancelled or rejected pairing".into(),
                ));
            }
        }

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        {
            let mut store = ctx.trust_store.lock().unwrap();
            let existing_policy = store
                .get(&remote_peer_id)
                .and_then(|r| r.auto_accept_policy.clone());
            let first_seen = store
                .get(&remote_peer_id)
                .map(|r| r.first_seen)
                .unwrap_or(now);
            let pair_secret = store
                .get(&remote_peer_id)
                .and_then(|r| r.pair_secret.clone());
            store.insert(PeerRecord {
                peer_id: remote_peer_id,
                static_pub: remote_static_pub,
                first_seen,
                last_seen: now,
                last_display_name: peer_name.clone(),
                level: TrustLevel::Trusted,
                auto_accept_policy: Some(existing_policy.unwrap_or_default()),
                pair_secret,
            });
        }

        let _ = ctx.event_tx.send(EngineEvent::PeerPaired {
            session: session_handle,
            peer_id: remote_peer_id,
            peer_name: peer_name.clone(),
            trust_level: TrustLevel::Trusted,
        });
        ctx.set_state(SessionState::Completed, Some("Paired and trusted".into()));
        return Ok(());
    }

    // 4. Data Connection Binding (NNpsk0 Multiplexer §5.4, #21)
    let negotiated_suite = primary_link.negotiated.cipher_suite;
    let handshake_hash = outcome.handshake_hash;
    let remote_addr = primary_link.candidate.remote_addr;

    let (data_streams, listener_extra_rx): (
        Vec<FramedRecordStream<TcpStream>>,
        Option<tokio::sync::mpsc::Receiver<FramedRecordStream<TcpStream>>>,
    ) = match transport_role {
        TransportRole::Dialer => {
            // Dial initial auxiliary data streams concurrently so startup takes 1 RTT instead of N RTTs (#22).
            let dial_futs = (1..=(initial_data_conns as u8)).map(|conn_index| {
                let max_attempts: u32 = if conn_index == 1 { 8 } else { 5 };
                dial_one_data_stream(
                    remote_addr,
                    session_id,
                    handshake_hash,
                    negotiated_suite,
                    conn_index,
                    max_attempts,
                )
            });
            let results = futures_util::future::join_all(dial_futs).await;
            let mut conns = Vec::with_capacity(initial_data_conns);
            let mut first_err = None;
            for res in results {
                match res {
                    Ok(stream) => conns.push(stream),
                    Err(e) => {
                        if first_err.is_none() {
                            first_err = Some(e);
                        }
                    }
                }
            }
            if conns.is_empty() {
                return Err(first_err.unwrap_or_else(|| {
                    CoreError::Connection("Failed to join any data stream".into())
                }));
            }
            (conns, None)
        }
        TransportRole::Listener => {
            // Wait for the first authenticated JoinData stream, drain any peers already queued,
            // and forward data_rx into the receiver pipeline so additional initial or mid-session
            // adaptive streams join immediately with zero startup wait (#21).
            let mut conns = Vec::with_capacity(initial_data_conns);
            let first = tokio::time::timeout(Duration::from_secs(120), data_rx.recv())
                .await
                .map_err(|_| {
                    CoreError::Handshake(
                        "No data connections joined listener within timeout".into(),
                    )
                })?
                .ok_or_else(|| {
                    CoreError::Handshake(
                        "No data connections joined listener within timeout".into(),
                    )
                })?;
            conns.push(first);
            while let Ok(extra) = data_rx.try_recv() {
                conns.push(extra);
            }
            (conns, Some(data_rx))
        }
    };

    ctx.session_path_stats.lock().unwrap().insert(
        session_handle,
        (
            detected_link_class,
            measured_rtt_ms,
            data_streams.len().clamp(1, u8::MAX as usize) as u8,
        ),
    );

    let path_stats_ref = Arc::clone(&ctx.session_path_stats);
    let on_conns_changed: ActiveConnsChangedFn = Arc::new(move |active_conns: u8| {
        path_stats_ref.lock().unwrap().insert(
            session_handle,
            (detected_link_class, measured_rtt_ms, active_conns.max(1)),
        );
    });

    // 5. Run Transfer Pipeline (Sender or Receiver §6.6)
    match data_role {
        DataRole::Sender => {
            let scan_result = SourceScanner::scan_inputs(&source_inputs)?;
            let skipped_symlinks = scan_result.skipped_symlinks;
            if skipped_symlinks > 0 {
                ctx.diagnostics.record(
                    DiagnosticLevel::Info,
                    Some(session_handle),
                    format!(
                        "Skipped {} symlink{} during folder scan",
                        skipped_symlinks,
                        if skipped_symlinks == 1 { "" } else { "s" }
                    ),
                    None,
                );
            }
            let source_reader = Arc::new(SourceReader::new(&scan_result));

            let sender_config = SenderConfig {
                chunk_size: 512 * 1024,
                link_speed_bps: detected_link_info.estimated_goodput_bytes_per_sec().max(1),
                compression_level: 3,
                enable_compression: true,
                corrupt_segment_once: None,
                offer_id: Some(explicit_offer_id.unwrap_or_else(rand::random)),
                is_clipboard: is_clipboard_send,
            };

            let dial_stream_fn: Option<DialDataStreamFn<TcpStream>> =
                if transport_role == TransportRole::Dialer && max_data_conns > data_streams.len() {
                    Some(Arc::new(move |conn_index: u8| {
                        Box::pin(async move {
                            dial_one_data_stream(
                                remote_addr,
                                session_id,
                                handshake_hash,
                                negotiated_suite,
                                conn_index,
                                2,
                            )
                            .await
                            .map_err(|e| pb_transfer::TransferError::Protocol(e.to_string()))
                        })
                    }))
                } else {
                    None
                };

            let sender_adaptive = SenderAdaptiveHooks::for_link(
                transfer_link_class,
                max_data_conns.clamp(1, 16) as u8,
                u32::from(measured_rtt_ms),
                dial_stream_fn,
                Some(on_conns_changed.clone()),
            );

            let tcp_stats_acc: Arc<Mutex<Option<pb_net::tcp_info::TcpSocketStats>>> =
                Arc::new(Mutex::new(None));
            #[cfg(any(target_os = "linux", target_os = "android"))]
            let _tcp_sampler_guard = TcpSamplerGuard(
                data_streams
                    .first()
                    .and_then(|ds| pb_net::tcp_info::dup_tcp_fd(ds.get_ref()))
                    .map(|owned_fd| {
                        let acc = Arc::clone(&tcp_stats_acc);
                        tokio::spawn(async move {
                            use std::os::fd::AsRawFd;
                            let mut interval =
                                tokio::time::interval(std::time::Duration::from_secs(1));
                            loop {
                                interval.tick().await;
                                if let Some(s) =
                                    pb_net::tcp_info::sample_tcp_info_fd(owned_fd.as_raw_fd())
                                {
                                    let mut guard = acc.lock().unwrap();
                                    match guard.as_mut() {
                                        Some(agg) => {
                                            agg.rtt_us = s.rtt_us;
                                            agg.rtt_var_us = s.rtt_var_us;
                                            agg.total_retrans =
                                                agg.total_retrans.max(s.total_retrans);
                                            agg.snd_cwnd = agg.snd_cwnd.max(s.snd_cwnd);
                                            agg.delivery_rate_bps =
                                                agg.delivery_rate_bps.max(s.delivery_rate_bps);
                                            agg.samples = agg.samples.saturating_add(1);
                                        }
                                        None => *guard = Some(s),
                                    }
                                }
                            }
                        })
                    }),
            );

            let outcome_res = run_sender_session_adaptive(
                control_stream,
                data_streams,
                scan_result,
                source_reader,
                PeerId::from_public_key(&ctx.identity.static_pub).0,
                ctx.telemetry.clone(),
                sender_config,
                Some(sender_adaptive),
            )
            .await;

            #[cfg(any(target_os = "linux", target_os = "android"))]
            drop(_tcp_sampler_guard);

            let outcome: SenderOutcome = match outcome_res {
                Ok(o) => o,
                Err(e) => {
                    ctx.set_state(
                        SessionState::Reconnecting,
                        Some(format!("Transfer dropped: {e}")),
                    );
                    return Err(e.into());
                }
            };

            {
                let snap =
                    ctx.telemetry
                        .tick(session_handle, pb_transfer::SessionState::Finish, true);
                let mut totals = ctx.session_totals.lock().unwrap();
                if totals.len() >= 64 {
                    if let Some(&oldest_key) = totals.keys().min() {
                        totals.remove(&oldest_key);
                    }
                }
                totals.insert(session_handle, (snap.files_total, snap.bytes_total));
                let mut meta_map = ctx.session_telemetry_meta.lock().unwrap();
                let entry = meta_map.entry(session_handle).or_default();
                entry.zstd_used = Some(outcome.zstd_used);
                entry.wire_bytes = Some(outcome.wire_bytes);
                entry.streams_peak = Some(outcome.streams_peak);
                entry.hash_retries = Some(outcome.hash_retries);
                entry.resumed_bytes = Some(outcome.resumed_bytes);
                entry.stage_attribution = outcome.stage_attribution.clone();
                entry.tcp_stats = tcp_stats_acc.lock().unwrap().clone();
                entry.skipped_symlinks = (skipped_symlinks > 0).then_some(skipped_symlinks);
                let _ = ctx.progress_tx.send(Some(ProgressTick {
                    session: session_handle,
                    state: SessionState::Completed,
                    bytes_done: outcome.bytes_transferred,
                    bytes_total: snap.bytes_total.max(outcome.bytes_transferred),
                    total_is_final: true,
                    files_done: outcome.files_transferred.min(u32::MAX as u64) as u32,
                    files_total: snap
                        .files_total
                        .max(outcome.files_transferred.min(u32::MAX as u64) as u32),
                    speed_bps: snap.speed_bps,
                    eta_seconds: snap.eta_seconds,
                    paths: vec![PathStat {
                        class: detected_link_class,
                        speed_bps: snap.speed_bps,
                        rtt_ms: measured_rtt_ms,
                        connections: outcome.streams_peak.max(1),
                    }],
                }));
            }
            let _ = ctx.event_tx.send(EngineEvent::SessionCompleted {
                session: session_handle,
                files: outcome.files_transferred,
                bytes: outcome.bytes_transferred,
            });
            ctx.set_state(SessionState::Completed, None);
        }
        DataRole::Receiver => {
            ctx.set_state(SessionState::WaitingForAccept, None);

            // Set up offer gate with admission limits (§5.7: max 4 pending offers, max 1 active transfer)
            let event_tx_clone = ctx.event_tx.clone();
            let trust_store_clone = ctx.trust_store.clone();
            let offer_rx_cell = Arc::new(Mutex::new(ctx.offer_rx.take()));
            let peer_name_arc = Arc::new(peer_name.clone());
            let recent_offers = ctx.recent_accepted_offers.clone();
            let limiter_clone = ctx.limiter.clone();
            let active_guard_slot: Arc<Mutex<Option<ActiveSessionGuard>>> =
                Arc::new(Mutex::new(None));
            let active_guard_gate = Arc::clone(&active_guard_slot);
            let effective_dest_slot: Arc<Mutex<PathBuf>> =
                Arc::new(Mutex::new(default_dest_dir.clone()));
            let effective_dest_gate = Arc::clone(&effective_dest_slot);
            let clipboard_pending_dir_gate = ctx.clipboard_pending_dir.clone();

            let offer_gate = Arc::new(
                move |offer: Offer| -> BoxFuture<'static, Result<OfferDecision, WireErrorCode>> {
                    let event_tx = event_tx_clone.clone();
                    let trust_store = trust_store_clone.clone();
                    let offer_rx = offer_rx_cell.lock().unwrap().take();
                    let p_name = peer_name_arc.clone();
                    let recent_offers = recent_offers.clone();
                    let limiter = limiter_clone.clone();
                    let active_guard_slot = active_guard_gate.clone();
                    let effective_dest_slot = effective_dest_gate.clone();
                    let clipboard_pending_dir = clipboard_pending_dir_gate.clone();

                    Box::pin(async move {
                        // Check if this offer was recently accepted (Reconnect-as-Resume §6.12)
                        {
                            let mut recent = recent_offers.lock().unwrap();
                            let now = Instant::now();
                            recent.retain(|_, &mut exp| exp > now);
                            if recent.contains_key(&(remote_peer_id, offer.offer_id)) {
                                let active_guard = limiter.acquire_active_session()?;
                                *active_guard_slot.lock().unwrap() = Some(active_guard);
                                return Ok(OfferDecision {
                                    accept: true,
                                    dest_dir: None,
                                    collision_policy: default_collision_policy,
                                    auto_accept_policy: None,
                                });
                            }
                        }

                        // Check if peer is Trusted and auto-accept applies
                        let trust_info = {
                            let store = trust_store.lock().unwrap();
                            store
                                .get(&remote_peer_id)
                                .map(|p| (p.level, p.auto_accept_policy.clone()))
                        };

                        let (trust_level, auto_accept_policy) =
                            trust_info.unwrap_or((TrustLevel::Unknown, None));

                        let is_clipboard = offer.features.clipboard
                            || (offer.summary.root_names.len() == 1
                                && offer.summary.root_names[0].ends_with(".pbnote.txt"));

                        if trust_level == TrustLevel::Trusted && !offer.summary.has_executables_hint
                        {
                            let policy = auto_accept_policy.unwrap_or_default();
                            let kind_allowed = if is_clipboard {
                                policy.auto_accept_clipboard
                            } else {
                                policy.auto_accept_files
                            };
                            let root_refs: Vec<&str> = offer
                                .summary
                                .root_names
                                .iter()
                                .map(|s| s.as_str())
                                .collect();
                            if kind_allowed
                                && policy.check_offer(offer.summary.bytes_est, &root_refs)
                            {
                                let active_guard = limiter.acquire_active_session()?;
                                *active_guard_slot.lock().unwrap() = Some(active_guard);
                                recent_offers.lock().unwrap().insert(
                                    (remote_peer_id, offer.offer_id),
                                    Instant::now() + Duration::from_secs(120),
                                );
                                let is_ephemeral_cache = is_ephemeral_clipboard_cache_offer(
                                    is_clipboard,
                                    &offer.summary.root_names,
                                );
                                let target_dest = if is_ephemeral_cache {
                                    let _ = std::fs::create_dir_all(&clipboard_pending_dir);
                                    *effective_dest_slot.lock().unwrap() =
                                        clipboard_pending_dir.clone();
                                    Some(clipboard_pending_dir.clone())
                                } else {
                                    None
                                };
                                let effective_collision_policy = if is_ephemeral_cache {
                                    CollisionPolicy::Overwrite
                                } else {
                                    default_collision_policy
                                };
                                let auto_meta = serde_json::json!({
                                    "auto_accept": true,
                                    "peer_id": remote_peer_id.to_string(),
                                    "peer_name": (*p_name).clone(),
                                    "root_names": offer.summary.root_names,
                                    "files_est": offer.summary.files_est,
                                    "bytes_est": offer.summary.bytes_est,
                                    "is_clipboard": is_clipboard,
                                    "auto_copy": is_clipboard && policy.auto_copy_clipboard,
                                    "dest_dir": target_dest.as_ref().map(|d| d.to_string_lossy().to_string()),
                                });
                                let _ = event_tx.send(EngineEvent::SessionStateChanged {
                                    session: session_handle,
                                    state: SessionState::Manifest,
                                    detail: Some(auto_meta.to_string()),
                                });
                                return Ok(OfferDecision {
                                    accept: true,
                                    dest_dir: target_dest,
                                    collision_policy: effective_collision_policy,
                                    auto_accept_policy: Some(policy),
                                });
                            }
                        }

                        // Reserve a pending offer slot (max 4 pending offers globally §5.7)
                        let pending_guard = limiter.acquire_pending_offer()?;

                        // Emit IncomingOffer and wait for user decision
                        let _ = event_tx.send(EngineEvent::IncomingOffer {
                            session: session_handle,
                            peer_id: remote_peer_id,
                            peer_name: (*p_name).clone(),
                            trust_level,
                            summary: offer.summary.clone(),
                            is_clipboard,
                        });

                        let rx = offer_rx.ok_or(WireErrorCode::Busy)?;
                        match tokio::time::timeout(Duration::from_secs(120), rx).await {
                            Ok(Ok(mut decision)) => {
                                if decision.accept {
                                    let active_guard = limiter.promote_to_active(pending_guard)?;
                                    *active_guard_slot.lock().unwrap() = Some(active_guard);
                                    if is_ephemeral_clipboard_cache_offer(
                                        is_clipboard,
                                        &offer.summary.root_names,
                                    ) && decision.dest_dir.is_none()
                                    {
                                        let _ = std::fs::create_dir_all(&clipboard_pending_dir);
                                        decision.dest_dir = Some(clipboard_pending_dir.clone());
                                        decision.collision_policy = CollisionPolicy::Overwrite;
                                    }
                                    if let Some(ref custom_dest) = decision.dest_dir {
                                        *effective_dest_slot.lock().unwrap() = custom_dest.clone();
                                    }
                                    recent_offers.lock().unwrap().insert(
                                        (remote_peer_id, offer.offer_id),
                                        Instant::now() + Duration::from_secs(120),
                                    );
                                }
                                Ok(decision)
                            }
                            _ => Err(WireErrorCode::Rejected),
                        }
                    })
                },
            );

            let dest_dir = default_dest_dir.clone();
            let scoped_journal_dir = ctx
                .clipboard_pending_dir
                .parent()
                .map(|p| p.join("journals"))
                .unwrap_or_else(|| std::env::temp_dir().join("peerbolt_journals"));
            if !pb_storage::is_scoped_storage_root(&dest_dir) {
                std::fs::create_dir_all(&dest_dir)
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
            }
            let storage_provider =
                open_storage_provider(&dest_dir).map_err(|e| CoreError::Storage(e.to_string()))?;
            let journal_path = crate::engine::resolve_journal_path(&dest_dir, &scoped_journal_dir);
            let journal = Arc::new(tokio::sync::Mutex::new(
                Journal::open_or_create(&journal_path)
                    .map_err(|e| CoreError::Storage(e.to_string()))?,
            ));

            let untrusted_quarantine = !matches!(
                verification,
                PeerVerificationResult::Known(TrustLevel::Trusted)
            );
            let receiver_config = ReceiverConfig {
                collision_policy: default_collision_policy,
                reserve_bytes: 100 * 1024 * 1024,
                durability: ctx.durability,
                abort_after_committed_segments: None,
                offer_gate: Some(offer_gate),
                untrusted_quarantine,
            };

            let receiver_adaptive = listener_extra_rx.map(|extra_data_rx| ReceiverAdaptiveHooks {
                extra_data_rx,
                on_active_conns_changed: Some(on_conns_changed.clone()),
            });

            let recv_tcp_stats_acc: Arc<Mutex<Option<pb_net::tcp_info::TcpSocketStats>>> =
                Arc::new(Mutex::new(None));
            #[cfg(any(target_os = "linux", target_os = "android"))]
            let _recv_tcp_sampler_guard = TcpSamplerGuard(
                data_streams
                    .first()
                    .and_then(|ds| pb_net::tcp_info::dup_tcp_fd(ds.get_ref()))
                    .map(|owned_fd| {
                        let acc = Arc::clone(&recv_tcp_stats_acc);
                        tokio::spawn(async move {
                            use std::os::fd::AsRawFd;
                            let mut interval =
                                tokio::time::interval(std::time::Duration::from_secs(1));
                            loop {
                                interval.tick().await;
                                if let Some(s) =
                                    pb_net::tcp_info::sample_tcp_info_fd(owned_fd.as_raw_fd())
                                {
                                    let mut guard = acc.lock().unwrap();
                                    match guard.as_mut() {
                                        Some(agg) => {
                                            agg.rtt_us = s.rtt_us;
                                            agg.rtt_var_us = s.rtt_var_us;
                                            agg.total_retrans =
                                                agg.total_retrans.max(s.total_retrans);
                                            agg.snd_cwnd = agg.snd_cwnd.max(s.snd_cwnd);
                                            agg.delivery_rate_bps =
                                                agg.delivery_rate_bps.max(s.delivery_rate_bps);
                                            agg.samples = agg.samples.saturating_add(1);
                                        }
                                        None => *guard = Some(s),
                                    }
                                }
                            }
                        })
                    }),
            );

            let outcome_res = run_receiver_session_adaptive(
                control_stream,
                data_streams,
                storage_provider,
                journal,
                dest_dir,
                remote_peer_id.0,
                ctx.telemetry.clone(),
                receiver_config,
                receiver_adaptive,
            )
            .await;

            #[cfg(any(target_os = "linux", target_os = "android"))]
            drop(_recv_tcp_sampler_guard);

            let outcome: ReceiverOutcome = outcome_res?;

            // Release active session slot explicitly after pipeline finishes
            drop(active_guard_slot.lock().unwrap().take());

            // Remove orphan .peerbolt.journal when clean completion leaves no .part files
            if outcome.failures == 0 {
                let final_dest = effective_dest_slot.lock().unwrap().clone();
                crate::engine::cleanup_orphan_scoped_journal(&final_dest, &scoped_journal_dir);
            }

            {
                let snap =
                    ctx.telemetry
                        .tick(session_handle, pb_transfer::SessionState::Finish, true);
                let mut totals = ctx.session_totals.lock().unwrap();
                if totals.len() >= 64 {
                    if let Some(&oldest_key) = totals.keys().min() {
                        totals.remove(&oldest_key);
                    }
                }
                totals.insert(session_handle, (snap.files_total, snap.bytes_total));
                let mut meta_map = ctx.session_telemetry_meta.lock().unwrap();
                let entry = meta_map.entry(session_handle).or_default();
                entry.zstd_used = Some(outcome.zstd_used);
                entry.wire_bytes = Some(outcome.wire_bytes);
                entry.streams_peak = Some(outcome.streams_peak);
                entry.hash_retries = Some(outcome.hash_retries);
                entry.resumed_bytes = Some(outcome.resumed_bytes);
                entry.stage_attribution = outcome.stage_attribution.clone();
                entry.tcp_stats = recv_tcp_stats_acc.lock().unwrap().clone();
                let _ = ctx.progress_tx.send(Some(ProgressTick {
                    session: session_handle,
                    state: SessionState::Completed,
                    bytes_done: outcome.bytes_transferred,
                    bytes_total: snap.bytes_total.max(outcome.bytes_transferred),
                    total_is_final: true,
                    files_done: outcome.files_transferred.min(u32::MAX as u64) as u32,
                    files_total: snap
                        .files_total
                        .max(outcome.files_transferred.min(u32::MAX as u64) as u32),
                    speed_bps: snap.speed_bps,
                    eta_seconds: snap.eta_seconds,
                    paths: vec![PathStat {
                        class: detected_link_class,
                        speed_bps: snap.speed_bps,
                        rtt_ms: measured_rtt_ms,
                        connections: outcome.streams_peak.max(1),
                    }],
                }));
            }
            let _ = ctx.event_tx.send(EngineEvent::SessionCompleted {
                session: session_handle,
                files: outcome.files_transferred,
                bytes: outcome.bytes_transferred,
            });
            ctx.set_state(SessionState::Completed, None);
        }
    }

    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
struct TcpSamplerGuard(Option<tokio::task::JoinHandle<()>>);

#[cfg(any(target_os = "linux", target_os = "android"))]
impl Drop for TcpSamplerGuard {
    fn drop(&mut self) {
        if let Some(h) = self.0.take() {
            h.abort();
        }
    }
}
