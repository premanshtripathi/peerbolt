// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Top-level engine facade for Peerbolt.
//!
//! Defined in `docs/ARCHITECTURE.md`.
//! Integrates:
//! - Local TCP listener with fallback across ports 41330..=41349.
//! - Pre-Authentication DoS limiter and admission control.
//! - Background accept loop and 10 Hz telemetry progress ticker.
//! - Panic containment wrapping all spawned tasks (§3.5).
//! - Clean async lifecycle and cancellation.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::FutureExt;
use pb_crypto::identity::{IdentityKeyPair, PeerId};
use pb_crypto::kdf::data_psk;
use pb_crypto::noise::{
    control_prologue, data_prologue, ControlDialerHandshake, ControlListenerHandshake,
    DataListenerHandshake, HandshakeMsg2Payload, JoinAckPayload, MAX_HANDSHAKE_MSG_LEN,
};
use pb_crypto::qr::{QrNonceRegistry, QrPairingPayload, WifiSecurity};
use pb_crypto::sas::sas_commit;
use pb_crypto::trust::{TrustLevel, TrustStore};
use pb_net::race::{
    connect_race_with_options, CandidateAddr, ConnectedLink, LinkMeta, RaceOptions,
};
use pb_net::LinkClass;
use pb_proto::frame::WireErrorCode;
use pb_proto::hello::{
    negotiate, Hello, HelloIntent, TransportRole, FEATURE_LINK_TEST, FEATURE_PAIR_ONLY,
    FEATURE_PROBE_ONLY, FEATURE_ZSTD,
};
use pb_proto::messages::CollisionPolicy;
use pb_storage::source::SourceInput;
use pb_transfer::pipeline::OfferDecision;
use pb_transfer::telemetry::TransferTelemetry;
use pb_transfer::wire::FramedRecordStream;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, oneshot, watch};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, warn};

use crate::diagnostics::{DiagnosticLevel, DiagnosticsBuffer};
use crate::error::CoreError;
use crate::events::{EngineEvent, PathStat, ProgressTick, SessionState};
use crate::limiter::PreAuthLimiter;
use crate::session::{
    detect_coarse_os_version, execute_session, read_handshake_msg, read_hello, write_handshake_msg,
    write_hello, ActiveSessionRegistry, DataRole, RecentOffersCache, SessionContext,
    SessionPathStatsMap, SessionTelemetryMeta, SessionTelemetryMetaMap, SessionTotalsMap,
    HELLO_TIMEOUT, WHOLE_HANDSHAKE_TIMEOUT,
};

/// Incoming connection visibility policy enforced right after Noise XX handshake.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum IncomingVisibility {
    /// Accept connections from any peer on the local network.
    #[default]
    Everyone,
    /// Accept connections only from peers marked `TrustLevel::Trusted` (or active QR pair).
    TrustedOnly,
    /// Reject all incoming connections.
    Hidden,
}

/// Magic bytes identifying a versioned `identity.key` file header (N4).
pub const IDENTITY_FILE_MAGIC: [u8; 4] = *b"PBI1";

/// Current `identity.key` binary format version.
pub const IDENTITY_FILE_VERSION: u16 = 1;

/// Length of the versioned `identity.key` header in bytes (`magic[4] || version[2] || reserved[2]`).
pub const IDENTITY_FILE_HEADER_LEN: usize = 8;

/// Engine configuration parameters.
#[derive(Clone, Debug)]
pub struct EngineConfig {
    /// Human-readable local device display name.
    pub display_name: String,
    /// Preferred TCP listen port (0 to request standard fallback range 41330..=41349).
    pub listen_port: u16,
    /// Local address to bind TCP listener.
    pub bind_addr: IpAddr,
    /// Default destination directory for received transfers.
    pub default_dest_dir: PathBuf,
    /// Default collision resolution policy for received files.
    pub default_collision_policy: CollisionPolicy,
    /// Target number of parallel data connections per session (`0` = adaptive per §7.3, `1..=8` = fixed).
    pub num_data_connections: usize,
    /// Disk sync durability policy (default DurabilityMode::Safe).
    pub durability: pb_storage::sink::DurabilityMode,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            display_name: "Peerbolt Device".to_string(),
            listen_port: 0,
            bind_addr: IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)),
            default_dest_dir: std::env::temp_dir().join("PeerBoltReceived"),
            default_collision_policy: CollisionPolicy::AutoRename,
            num_data_connections: 0,
            durability: pb_storage::sink::DurabilityMode::Safe,
        }
    }
}

struct EngineInner {
    identity: Arc<IdentityKeyPair>,
    trust_store: Arc<Mutex<TrustStore>>,
    qr_registry: Arc<Mutex<QrNonceRegistry>>,
    limiter: Arc<PreAuthLimiter>,
    diagnostics: Arc<DiagnosticsBuffer>,
    active_registry: Arc<ActiveSessionRegistry>,
    blocked_keys: Arc<Mutex<HashMap<[u8; 32], Instant>>>,
    cancel_token: CancellationToken,
    event_tx: broadcast::Sender<EngineEvent>,
    progress_tx: watch::Sender<Option<ProgressTick>>,
    local_port: u16,
    config: EngineConfig,
    next_session_id: AtomicU32,
    active_telemetry: Arc<Mutex<HashMap<u32, Arc<TransferTelemetry>>>>,
    session_sas_channels: Arc<Mutex<HashMap<u32, oneshot::Sender<bool>>>>,
    session_offer_channels: Arc<Mutex<HashMap<u32, oneshot::Sender<OfferDecision>>>>,
    session_cancel_tokens: Arc<Mutex<HashMap<u32, CancellationToken>>>,
    session_delete_partial: Arc<Mutex<HashMap<u32, bool>>>,
    session_dest_dirs: Arc<Mutex<HashMap<u32, (PathBuf, std::time::SystemTime)>>>,
    recent_accepted_offers: RecentOffersCache,
    session_states: Arc<Mutex<HashMap<u32, Arc<Mutex<SessionState>>>>>,
    local_device_class: Mutex<String>,
    local_os_version: Mutex<Option<String>>,
    session_path_stats: SessionPathStatsMap,
    session_peer_device_class: Arc<Mutex<HashMap<u32, String>>>,
    session_peer_device_os: Arc<Mutex<HashMap<u32, String>>>,
    session_totals: SessionTotalsMap,
    session_telemetry_meta: SessionTelemetryMetaMap,
    accept_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    active_conn_tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    incoming_visibility: Arc<Mutex<IncomingVisibility>>,
    clipboard_pending_dir: Arc<Mutex<PathBuf>>,
}

/// The top-level Peerbolt engine facade.
#[derive(Clone)]
pub struct PeerboltEngine {
    inner: Arc<EngineInner>,
}

impl PeerboltEngine {
    /// Initializes and starts a new Peerbolt engine with the given configuration.
    ///
    /// Starts the local TCP listener on `config.listen_port` (falling back across `41330..=41349`),
    /// begins the background connection accept loop, and spawns the 10 Hz progress ticker.
    /// Loads persisted identity keypair and MAC-protected trust store from `data_dir`,
    /// creating them on first launch so device Peer ID and verified peers survive restarts.
    pub fn load_or_create_persistent_state(
        data_dir: &std::path::Path,
    ) -> Result<(IdentityKeyPair, TrustStore, [u8; 32]), CoreError> {
        Self::load_or_create_persistent_state_with_key(data_dir, None)
    }

    /// Loads persisted state using an optional hardware-unwrapped 32-byte secret key
    /// (avoiding plaintext `identity.key` on disk when the platform keystore is active).
    pub fn load_or_create_persistent_state_with_key(
        data_dir: &std::path::Path,
        identity_secret_override: Option<[u8; 32]>,
    ) -> Result<(IdentityKeyPair, TrustStore, [u8; 32]), CoreError> {
        std::fs::create_dir_all(data_dir).map_err(|e| CoreError::Storage(e.to_string()))?;
        let key_path = data_dir.join("identity.key");
        let identity = if let Some(arr) = identity_secret_override {
            IdentityKeyPair::from_secret_bytes(arr)
                .map_err(|e| CoreError::Handshake(e.to_string()))?
        } else if key_path.exists() {
            let bytes = std::fs::read(&key_path).map_err(|e| CoreError::Storage(e.to_string()))?;
            if bytes.len() >= IDENTITY_FILE_HEADER_LEN && bytes[..4] == IDENTITY_FILE_MAGIC {
                let version = u16::from_be_bytes([bytes[4], bytes[5]]);
                if version != IDENTITY_FILE_VERSION {
                    return Err(CoreError::Storage(format!(
                        "Unsupported identity.key format version: {version}"
                    )));
                }
                if bytes[6] != 0 || bytes[7] != 0 || bytes.len() != IDENTITY_FILE_HEADER_LEN + 32 {
                    return Err(CoreError::Storage(
                        "Corrupt versioned identity.key file".into(),
                    ));
                }
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&bytes[IDENTITY_FILE_HEADER_LEN..]);
                IdentityKeyPair::from_secret_bytes(arr)
                    .map_err(|e| CoreError::Handshake(e.to_string()))?
            } else if bytes.len() == 32 {
                // Legacy v0 raw 32-byte identity key: load and atomically upgrade to v1 header format (N4).
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&bytes);
                let id = IdentityKeyPair::from_secret_bytes(arr)
                    .map_err(|e| CoreError::Handshake(e.to_string()))?;
                Self::write_versioned_identity_key(&key_path, &arr)?;
                id
            } else {
                let id =
                    IdentityKeyPair::generate().map_err(|e| CoreError::Handshake(e.to_string()))?;
                let mut arr = [0u8; 32];
                arr.copy_from_slice(id.secret_key().as_slice());
                Self::write_versioned_identity_key(&key_path, &arr)?;
                id
            }
        } else {
            let id =
                IdentityKeyPair::generate().map_err(|e| CoreError::Handshake(e.to_string()))?;
            let mut arr = [0u8; 32];
            arr.copy_from_slice(id.secret_key().as_slice());
            Self::write_versioned_identity_key(&key_path, &arr)?;
            id
        };

        let mac_key = blake3::derive_key(
            "Peerbolt 2026-10-20 trust-store-mac",
            identity.secret_key().as_slice(),
        );
        let trust_path = data_dir.join("trust.bin");
        let trust_store = if trust_path.exists() {
            let raw = std::fs::read(&trust_path).ok();
            match raw {
                Some(b) => match TrustStore::load_from_bytes(&b, &mac_key) {
                    Ok(ts) => {
                        if TrustStore::detect_format_version(&b) == 0 {
                            // Auto-upgrade legacy v0 headerless trust.bin to v1 atomically (N4).
                            Self::save_trust_store(data_dir, &mac_key, &ts);
                        }
                        ts
                    }
                    Err(pb_crypto::CryptoError::UnsupportedFormatVersion { format, version }) => {
                        return Err(CoreError::Storage(format!(
                            "Unsupported {format} format version: {version}"
                        )));
                    }
                    Err(_) => TrustStore::new(),
                },
                None => TrustStore::new(),
            }
        } else {
            TrustStore::new()
        };
        Ok((identity, trust_store, mac_key))
    }

    /// Atomically persists a 32-byte identity secret key with the 8-byte `PBI1` v1 header (N4).
    fn write_versioned_identity_key(
        key_path: &std::path::Path,
        secret: &[u8; 32],
    ) -> Result<(), CoreError> {
        let mut out = [0u8; IDENTITY_FILE_HEADER_LEN + 32];
        out[..4].copy_from_slice(&IDENTITY_FILE_MAGIC);
        out[4..6].copy_from_slice(&IDENTITY_FILE_VERSION.to_be_bytes());
        out[IDENTITY_FILE_HEADER_LEN..].copy_from_slice(secret);

        let tmp_path = key_path.with_extension("key.tmp");
        std::fs::write(&tmp_path, out).map_err(|e| CoreError::Storage(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp_path, key_path).map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Persists the MAC-protected trust store atomically to `data_dir/trust.bin`.
    pub fn save_trust_store(data_dir: &std::path::Path, mac_key: &[u8; 32], store: &TrustStore) {
        if let Ok(bytes) = store.save_to_bytes(mac_key) {
            let _ = std::fs::create_dir_all(data_dir);
            let tmp = data_dir.join("trust.bin.tmp");
            let dst = data_dir.join("trust.bin");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &dst);
            }
        }
    }

    /// Initializes and starts a new Peerbolt engine with an ephemeral identity.
    pub async fn start(config: EngineConfig) -> Result<Self, CoreError> {
        let identity =
            IdentityKeyPair::generate().map_err(|e| CoreError::Handshake(e.to_string()))?;
        Self::start_with_state(config, identity, TrustStore::new()).await
    }

    /// Starts the engine with a caller-provided (persisted) identity and trust store.
    pub async fn start_with_state(
        config: EngineConfig,
        identity: IdentityKeyPair,
        trust_store: TrustStore,
    ) -> Result<Self, CoreError> {
        let (listener, local_port) = Self::bind_listener(&config).await?;
        let identity = Arc::new(identity);
        let trust_store = Arc::new(Mutex::new(trust_store));
        let qr_registry = Arc::new(Mutex::new(QrNonceRegistry::new()));
        let limiter = Arc::new(PreAuthLimiter::new());
        let diagnostics = Arc::new(DiagnosticsBuffer::new());
        let active_registry = Arc::new(ActiveSessionRegistry::new());
        let blocked_keys = Arc::new(Mutex::new(HashMap::new()));
        let cancel_token = CancellationToken::new();

        let (event_tx, _) = broadcast::channel(256);
        let (progress_tx, _) = watch::channel(None);

        diagnostics.record(
            DiagnosticLevel::Info,
            None,
            format!("Peerbolt engine initialized on port {}", local_port),
            None,
        );

        let clipboard_pending_dir = Arc::new(Mutex::new(
            std::env::temp_dir().join("peerbolt_clipboard_pending"),
        ));
        let inner = Arc::new(EngineInner {
            identity,
            trust_store,
            qr_registry,
            limiter,
            diagnostics,
            active_registry,
            blocked_keys,
            cancel_token,
            event_tx,
            progress_tx,
            local_port,
            config,
            next_session_id: AtomicU32::new(1),
            active_telemetry: Arc::new(Mutex::new(HashMap::new())),
            session_sas_channels: Arc::new(Mutex::new(HashMap::new())),
            session_offer_channels: Arc::new(Mutex::new(HashMap::new())),
            session_cancel_tokens: Arc::new(Mutex::new(HashMap::new())),
            session_delete_partial: Arc::new(Mutex::new(HashMap::new())),
            session_dest_dirs: Arc::new(Mutex::new(HashMap::new())),
            recent_accepted_offers: Arc::new(Mutex::new(HashMap::new())),
            session_states: Arc::new(Mutex::new(HashMap::new())),
            local_device_class: Mutex::new("desktop".to_string()),
            local_os_version: Mutex::new(detect_coarse_os_version()),
            session_path_stats: Arc::new(Mutex::new(HashMap::new())),
            session_peer_device_class: Arc::new(Mutex::new(HashMap::new())),
            session_peer_device_os: Arc::new(Mutex::new(HashMap::new())),
            session_totals: Arc::new(Mutex::new(HashMap::new())),
            session_telemetry_meta: Arc::new(Mutex::new(HashMap::new())),
            accept_task: Mutex::new(None),
            active_conn_tasks: Mutex::new(Vec::new()),
            incoming_visibility: Arc::new(Mutex::new(IncomingVisibility::Everyone)),
            clipboard_pending_dir,
        });

        // 0. Record active Noise crypto backend into diagnostics (#19)
        let crypto_info = pb_crypto::noise::active_crypto_backend_info();
        inner.diagnostics.record(
            DiagnosticLevel::Info,
            None,
            "crypto_backend",
            Some(format!(
                "resolver={} hardware_aes_gcm={} preferred_cipher={}",
                crypto_info.resolver, crypto_info.hardware_aes_gcm, crypto_info.preferred_cipher
            )),
        );

        // 1. Spawn Accept Loop
        let accept_handle = Self::spawn_accept_loop(Arc::clone(&inner), listener);
        *inner.accept_task.lock().unwrap() = Some(accept_handle);

        // 2. Spawn 10 Hz Telemetry Ticker (§9.2)
        Self::spawn_progress_ticker(Arc::clone(&inner));

        // 3. Zero-data-loss launch hygiene: remove orphan .peerbolt.journal ONLY when
        //    zero .part files exist anywhere in dest_dir (never auto-deletes user .part files).
        //    Only runs when a journal file is present, and completes before sessions start.
        let hygiene_dest = inner.config.default_dest_dir.clone();
        if hygiene_dest.join(".peerbolt.journal").exists() {
            let _ = tokio::task::spawn_blocking(move || {
                if hygiene_dest.is_dir() {
                    cleanup_orphan_journal_if_no_parts(&hygiene_dest);
                }
            })
            .await;
        }

        // 4. Periodic 15-minute TTL sweeper for untouched ephemeral clipboard_pending/ items.
        {
            let sweeper_dir = Arc::clone(&inner.clipboard_pending_dir);
            let sweeper_cancel = inner.cancel_token.clone();
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(60));
                loop {
                    tokio::select! {
                        _ = sweeper_cancel.cancelled() => break,
                        _ = tick.tick() => {
                            let dir = sweeper_dir.lock().unwrap().clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                if dir.is_dir() {
                                    PeerboltEngine::sweep_expired_clipboard_pending(
                                        &dir,
                                        Duration::from_secs(15 * 60),
                                    );
                                }
                            }).await;
                        }
                    }
                }
            });
        }

        Ok(Self { inner })
    }

    /// Binds a non-blocking TCP listener with `SO_REUSEADDR` on Unix so rapid restarts rebind
    /// `41330` immediately without colliding with `TIME_WAIT` sockets.
    fn bind_tcp_reuse(addr: SocketAddr) -> std::io::Result<TcpListener> {
        use socket2::{Domain, Protocol, SockAddr, Socket, Type};

        let domain = match addr {
            SocketAddr::V4(_) => Domain::IPV4,
            SocketAddr::V6(_) => Domain::IPV6,
        };
        let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
        #[cfg(not(windows))]
        socket.set_reuse_address(true)?;
        socket.set_nonblocking(true)?;
        socket.bind(&SockAddr::from(addr))?;
        socket.listen(128)?;
        let std_listener: std::net::TcpListener = socket.into();
        TcpListener::from_std(std_listener)
    }

    /// Attempts to bind TCP listener on the configured port, falling back across range 41330..=41349.
    async fn bind_listener(config: &EngineConfig) -> Result<(TcpListener, u16), CoreError> {
        // If an explicit non-zero port was configured, attempt binding it first
        if config.listen_port != 0 {
            let addr = SocketAddr::new(config.bind_addr, config.listen_port);
            if let Ok(l) = Self::bind_tcp_reuse(addr) {
                let port = l
                    .local_addr()
                    .map_err(|e| CoreError::Connection(e.to_string()))?
                    .port();
                return Ok((l, port));
            }
        }

        // Loopback listeners with listen_port == 0 bind ephemeral OS port 0 directly
        // to eliminate port-range contention across concurrent local engines/tests (N1).
        if config.listen_port == 0 && config.bind_addr.is_loopback() {
            let addr = SocketAddr::new(config.bind_addr, 0);
            let l = Self::bind_tcp_reuse(addr)
                .map_err(|e| CoreError::Connection(format!("Failed to bind TCP listener: {e}")))?;
            let port = l
                .local_addr()
                .map_err(|e| CoreError::Connection(e.to_string()))?
                .port();
            return Ok((l, port));
        }

        // Fallback across normative range 41330..=41349 (Appendix A)
        for port in 41330..=41349 {
            let addr = SocketAddr::new(config.bind_addr, port);
            if let Ok(l) = Self::bind_tcp_reuse(addr) {
                return Ok((l, port));
            }
        }

        // Fallback to ephemeral OS port 0 if all standard range ports are in use
        let addr = SocketAddr::new(config.bind_addr, 0);
        let l = Self::bind_tcp_reuse(addr)
            .map_err(|e| CoreError::Connection(format!("Failed to bind TCP listener: {e}")))?;
        let port = l
            .local_addr()
            .map_err(|e| CoreError::Connection(e.to_string()))?
            .port();
        Ok((l, port))
    }

    /// Background TCP accept loop handling incoming control and data connections.
    fn spawn_accept_loop(
        inner: Arc<EngineInner>,
        listener: TcpListener,
    ) -> tokio::task::JoinHandle<()> {
        let cancel = inner.cancel_token.clone();
        tokio::spawn(async move {
            loop {
                let (stream, remote_addr) = tokio::select! {
                    _ = cancel.cancelled() => break,
                    accept_res = listener.accept() => {
                        match accept_res {
                            Ok(pair) => pair,
                            Err(e) => {
                                warn!("TCP accept error: {e}");
                                tokio::time::sleep(Duration::from_millis(50)).await;
                                continue;
                            }
                        }
                    }
                };

                crate::session::tune_tcp_stream(&stream);
                let inner_clone = Arc::clone(&inner);
                // Wrap incoming connection task with panic containment (§3.5)
                let conn_handle = tokio::spawn(async move {
                    let task = AssertUnwindSafe(async move {
                        inner_clone
                            .handle_incoming_connection(stream, remote_addr)
                            .await;
                    });
                    if let Err(panic_payload) = task.catch_unwind().await {
                        error!("Panic caught in accept handler: {:?}", panic_payload);
                    }
                });
                let mut tasks = inner.active_conn_tasks.lock().unwrap();
                tasks.retain(|h| !h.is_finished());
                tasks.push(conn_handle);
            }
        })
    }

    /// Spawns the 10 Hz progress ticker task (§9.2).
    fn spawn_progress_ticker(inner: Arc<EngineInner>) {
        let cancel = inner.cancel_token.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(100));
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = ticker.tick() => {
                        let telemetry_map = inner.active_telemetry.lock().unwrap();
                        let states_map = inner.session_states.lock().unwrap();
                        if let Some((&session, telem)) = telemetry_map.iter().max_by_key(|(&sid, _)| sid) {
                            let current_state = states_map
                                .get(&session)
                                .map(|s| *s.lock().unwrap())
                                .unwrap_or(SessionState::Streaming);
                            let t = telem.tick(session, pb_transfer::SessionState::Stream, true);
                            let (path_class, path_rtt_ms, path_conns) = inner
                                .session_path_stats
                                .lock()
                                .unwrap()
                                .get(&session)
                                .copied()
                                .unwrap_or((
                                    LinkClass::Wifi5or6GHz,
                                    1,
                                    inner.config.num_data_connections.clamp(1, u8::MAX as usize) as u8,
                                ));
                            let tick = ProgressTick {
                                session,
                                state: current_state,
                                bytes_done: t.bytes_done,
                                bytes_total: t.bytes_total,
                                total_is_final: t.total_is_final,
                                files_done: t.files_done,
                                files_total: t.files_total,
                                speed_bps: t.speed_bps,
                                eta_seconds: t.eta_seconds,
                                paths: vec![PathStat {
                                    class: path_class,
                                    speed_bps: t.speed_bps,
                                    rtt_ms: path_rtt_ms,
                                    connections: path_conns,
                                }],
                            };
                            let _ = inner.progress_tx.send(Some(tick));
                        }
                    }
                }
            }
        });
    }
}

/// Result returned by [`PeerboltEngine::probe_peer`] after a lightweight Msg1/Msg2 handshake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerProbeResult {
    /// Concrete `ip:port` socket address that answered the probe.
    pub resolved_addr: SocketAddr,
    /// Measured TCP + Hello round-trip time in milliseconds.
    pub rtt_ms: u16,
    /// Cryptographic 16-byte Peer ID derived from the responder's Noise static key.
    pub peer_id: PeerId,
    /// Responder's display name (if disclosed by visibility policy or known in local TrustStore).
    pub display_name: Option<String>,
    /// Responder's device class (e.g. `"desktop"`, `"phone"`).
    pub device_class: String,
    /// Responder's OS family (e.g. `"linux"`, `"android"`).
    pub device_os: Option<String>,
    /// Responder's coarse OS version.
    pub os_version: Option<String>,
    /// Responder's application version string.
    pub app_version: String,
    /// Current local trust classification for this peer.
    pub trust_level: TrustLevel,
    /// True when the remote peer withheld its display name (e.g., `Trusted Only` mode).
    pub visibility_restricted: bool,
}

/// Extension frame carrying synthetic memory-only link-test bytes (#41c / B10).
const EXT_LINK_TEST_DATA: u8 = 0xE1;
/// Extension frame signaling end-of-burst and returning confirmed receive totals (#41c / B10).
const EXT_LINK_TEST_DONE: u8 = 0xE2;
/// Safety byte ceiling for a single memory-only link speed test (64 GiB; covers 10s @ >40 Gbps).
const LINK_TEST_MAX_BYTES: u64 = 64 * 1024 * 1024 * 1024;

/// Result of an authenticated, zero-disk-I/O memory-only link speed test (#41c / B10).
#[derive(Clone, Debug)]
pub struct LinkSpeedTestResult {
    /// Concrete `ip:port` socket address tested.
    pub resolved_addr: SocketAddr,
    /// Remote peer display name (if disclosed or known in TrustStore).
    pub peer_name: Option<String>,
    /// Negotiated Noise cipher suite.
    pub cipher_suite: String,
    /// Measured TCP + Hello round-trip time in milliseconds.
    pub rtt_ms: u16,
    /// Total bytes confirmed received in memory by the remote peer.
    pub bytes_transferred: u64,
    /// Actual streaming duration in milliseconds.
    pub duration_ms: u64,
    /// Raw encrypted-channel throughput in bits per second.
    pub throughput_bps: u64,
    /// Kernel TCP RTT in microseconds (Linux/Android `TCP_INFO`, if available).
    pub kernel_rtt_us: Option<u32>,
    /// TCP retransmits observed during the link test burst (Linux/Android `TCP_INFO`).
    pub tcp_retransmits: Option<u32>,
    /// Sender congestion window in segments (Linux/Android `TCP_INFO`).
    pub snd_cwnd: Option<u32>,
    /// Kernel-estimated delivery rate in bits per second (Linux/Android `TCP_INFO`).
    pub delivery_rate_bps: Option<u64>,
}

impl EngineInner {
    /// Dispatches an accepted raw TCP connection (§5.4, §5.7).
    async fn handle_incoming_connection(
        self: Arc<Self>,
        mut stream: TcpStream,
        remote_addr: SocketAddr,
    ) {
        // 1. Acquire PreAuthLimiter guard (rate limits and concurrency caps §5.7)
        // and 2. Read dialer's 64-byte pre-handshake Hello.
        // When an authenticated session is active, allow a tight-timeout peek on
        // per-source rate/concurrency overflow ONLY for verified JoinData/RejoinControl
        // sockets carrying a registered session_id so parallel data bursts never flake (N1).
        let (pre_auth_guard, dialer_hello) = match self.limiter.acquire_connection(remote_addr.ip())
        {
            Ok(g) => {
                let h = match read_hello(&mut stream, HELLO_TIMEOUT).await {
                    Ok(h) => h,
                    Err(e) => {
                        debug!("Failed to read Hello from {}: {}", remote_addr, e);
                        return;
                    }
                };
                (g, h)
            }
            Err(e)
                if matches!(
                    e,
                    crate::limiter::LimiterError::SourceRateLimitExceeded
                        | crate::limiter::LimiterError::SourceConcurrentLimitExceeded
                ) && self.active_registry.has_active_sessions() =>
            {
                let h = match read_hello(&mut stream, Duration::from_millis(500)).await {
                    Ok(h)
                        if matches!(
                            h.intent,
                            HelloIntent::JoinData | HelloIntent::RejoinControl
                        ) && self.active_registry.get(&h.hint).is_some() =>
                    {
                        h
                    }
                    _ => {
                        debug!(
                            "PreAuthLimiter rejected connection from {}: {}",
                            remote_addr, e
                        );
                        return;
                    }
                };
                (self.limiter.bypass_guard(remote_addr.ip()), h)
            }
            Err(e) => {
                debug!(
                    "PreAuthLimiter rejected connection from {}: {}",
                    remote_addr, e
                );
                return;
            }
        };

        // 3. Demultiplex connection intent
        match dialer_hello.intent {
            HelloIntent::JoinData => {
                // Secondary data connection joining an existing session (§5.4)
                let session_id = dialer_hello.hint;
                let mut registered = self.active_registry.get(&session_id);
                if registered.is_none() {
                    for _ in 0..10 {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        if let Some(r) = self.active_registry.get(&session_id) {
                            registered = Some(r);
                            break;
                        }
                    }
                }
                let registered = match registered {
                    Some(r) => r,
                    None => {
                        debug!("Unknown session_id in JoinData from {}", remote_addr);
                        return;
                    }
                };

                pre_auth_guard.mark_data_join();
                pre_auth_guard.defuse();

                let listener_hello = Hello {
                    proto_min: 1,
                    proto_max: 1,
                    role: TransportRole::Listener,
                    cipher_caps: pb_crypto::local_cipher_caps(),
                    feature_bits: 0,
                    intent: HelloIntent::JoinData,
                    sas_commit: [0u8; 32],
                    hint: session_id,
                };

                if write_hello(&mut stream, &listener_hello).await.is_err() {
                    return;
                }

                let msg1_bytes =
                    match read_handshake_msg(&mut stream, WHOLE_HANDSHAKE_TIMEOUT).await {
                        Ok(b) => b,
                        Err(_) => return,
                    };

                // Try available connection indices 1..=16
                let dt_prologue = data_prologue(&dialer_hello.encode(), &listener_hello.encode());
                let mut matched = None;

                for i in 1..=16u8 {
                    if registered.used_conn_indices.lock().unwrap().contains(&i) {
                        continue;
                    }
                    let psk = data_psk(&registered.handshake_hash, &session_id, i as u32);
                    if let Ok(mut handshake) =
                        DataListenerHandshake::new(registered.cipher_suite, &psk, &dt_prologue)
                    {
                        if let Ok(join) = handshake.read_msg1(&msg1_bytes) {
                            if join.conn_index == i {
                                matched = Some((i, handshake));
                                break;
                            }
                        }
                    }
                }

                if let Some((conn_idx, handshake)) = matched {
                    registered
                        .used_conn_indices
                        .lock()
                        .unwrap()
                        .insert(conn_idx);
                    let mut msg2_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
                    if let Ok((len2, rec_session)) =
                        handshake.write_msg2(&JoinAckPayload { ok: true }, &mut msg2_buf)
                    {
                        if write_handshake_msg(&mut stream, &msg2_buf[..len2])
                            .await
                            .is_ok()
                        {
                            let framed = FramedRecordStream::new(stream, rec_session);
                            let _ = registered.data_stream_tx.send(framed).await;
                        }
                    }
                } else {
                    debug!("Rogue data connection or invalid PSK from {}", remote_addr);
                }
            }
            HelloIntent::RejoinControl => {
                // Control connection rejoin (§5.4, §6.12)
                let session_id = dialer_hello.hint;
                let mut registered = self.active_registry.get(&session_id);
                if registered.is_none() {
                    for _ in 0..10 {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        if let Some(r) = self.active_registry.get(&session_id) {
                            registered = Some(r);
                            break;
                        }
                    }
                }
                let registered = match registered {
                    Some(r) => r,
                    None => {
                        debug!("Unknown session_id in RejoinControl from {}", remote_addr);
                        return;
                    }
                };

                pre_auth_guard.mark_data_join();
                pre_auth_guard.defuse();

                let listener_hello = Hello {
                    proto_min: 1,
                    proto_max: 1,
                    role: TransportRole::Listener,
                    cipher_caps: pb_crypto::local_cipher_caps(),
                    feature_bits: 0,
                    intent: HelloIntent::RejoinControl,
                    sas_commit: [0u8; 32],
                    hint: session_id,
                };

                if write_hello(&mut stream, &listener_hello).await.is_err() {
                    return;
                }

                let msg1_bytes =
                    match read_handshake_msg(&mut stream, WHOLE_HANDSHAKE_TIMEOUT).await {
                        Ok(b) => b,
                        Err(_) => return,
                    };

                let dt_prologue = data_prologue(&dialer_hello.encode(), &listener_hello.encode());
                let mut matched = None;

                for n in 1..=10u32 {
                    let label = 0x8000_0000 + n;
                    let psk = data_psk(&registered.handshake_hash, &session_id, label);
                    if let Ok(mut handshake) =
                        DataListenerHandshake::new(registered.cipher_suite, &psk, &dt_prologue)
                    {
                        if let Ok(join) = handshake.read_msg1(&msg1_bytes) {
                            matched = Some((n, handshake, join));
                            break;
                        }
                    }
                }

                if let Some((rejoin_idx, handshake, _join)) = matched {
                    *registered.rejoin_count.lock().unwrap() = rejoin_idx;
                    let mut msg2_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
                    if let Ok((len2, rec_session)) =
                        handshake.write_msg2(&JoinAckPayload { ok: true }, &mut msg2_buf)
                    {
                        if write_handshake_msg(&mut stream, &msg2_buf[..len2])
                            .await
                            .is_ok()
                        {
                            let framed = FramedRecordStream::new(stream, rec_session);
                            let _ = registered.rejoin_control_tx.send(framed).await;
                        }
                    }
                } else {
                    debug!("Invalid PSK for RejoinControl from {}", remote_addr);
                }
            }
            HelloIntent::Normal | HelloIntent::QrPair => {
                if (dialer_hello.feature_bits & FEATURE_PROBE_ONLY) != 0 {
                    let vis = *self.incoming_visibility.lock().unwrap();
                    if vis == IncomingVisibility::Hidden {
                        debug!("Ignoring peer probe from {} while Hidden", remote_addr);
                        return;
                    }
                    let probe_listener_hello = Hello {
                        proto_min: 1,
                        proto_max: 1,
                        role: TransportRole::Listener,
                        cipher_caps: pb_crypto::local_cipher_caps(),
                        feature_bits: FEATURE_ZSTD | FEATURE_PROBE_ONLY,
                        intent: dialer_hello.intent,
                        sas_commit: [0u8; 32],
                        hint: [0u8; 16],
                    };
                    if write_hello(&mut stream, &probe_listener_hello)
                        .await
                        .is_err()
                    {
                        return;
                    }
                    let negotiated = match negotiate(&dialer_hello, &probe_listener_hello) {
                        Ok(n) => n,
                        Err(_) => return,
                    };
                    let prologue =
                        control_prologue(&dialer_hello.encode(), &probe_listener_hello.encode());
                    let mut hs = match ControlListenerHandshake::new(
                        &self.identity.static_sk,
                        negotiated.cipher_suite,
                        &prologue,
                        dialer_hello.sas_commit,
                    ) {
                        Ok(h) => h,
                        Err(_) => return,
                    };
                    let msg1 = match crate::session::read_handshake_msg(
                        &mut stream,
                        Duration::from_secs(4),
                    )
                    .await
                    {
                        Ok(m) => m,
                        Err(_) => return,
                    };
                    if hs.read_msg1(&msg1).is_err() {
                        return;
                    }
                    let msg2_payload = HandshakeMsg2Payload {
                        nonce_r: rand::random(),
                        session_id: rand::random(),
                        app_ver: env!("CARGO_PKG_VERSION").to_string(),
                        device_class: self.local_device_class.lock().unwrap().clone(),
                        os: Some(std::env::consts::OS.to_string()),
                        os_version: self.local_os_version.lock().unwrap().clone(),
                        display_name: if vis == IncomingVisibility::Everyone {
                            Some(self.config.display_name.clone())
                        } else {
                            None
                        },
                    };
                    let mut msg2_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
                    if let Ok(len2) = hs.write_msg2(&msg2_payload, &mut msg2_buf) {
                        let _ = crate::session::write_handshake_msg(&mut stream, &msg2_buf[..len2])
                            .await;
                    }
                    return;
                }

                if (dialer_hello.feature_bits & FEATURE_LINK_TEST) != 0 {
                    let vis = *self.incoming_visibility.lock().unwrap();
                    if vis == IncomingVisibility::Hidden {
                        debug!("Ignoring link speed test from {} while Hidden", remote_addr);
                        return;
                    }
                    if self.limiter.check_admission_capacity().is_err() {
                        return;
                    }
                    let lt_listener_hello = Hello {
                        proto_min: 1,
                        proto_max: 1,
                        role: TransportRole::Listener,
                        cipher_caps: pb_crypto::local_cipher_caps(),
                        feature_bits: FEATURE_ZSTD | FEATURE_LINK_TEST,
                        intent: dialer_hello.intent,
                        sas_commit: [0u8; 32],
                        hint: [0u8; 16],
                    };
                    if write_hello(&mut stream, &lt_listener_hello).await.is_err() {
                        return;
                    }
                    let negotiated = match negotiate(&dialer_hello, &lt_listener_hello) {
                        Ok(n) => n,
                        Err(_) => return,
                    };
                    let prologue =
                        control_prologue(&dialer_hello.encode(), &lt_listener_hello.encode());
                    let mut hs = match ControlListenerHandshake::new(
                        &self.identity.static_sk,
                        negotiated.cipher_suite,
                        &prologue,
                        dialer_hello.sas_commit,
                    ) {
                        Ok(h) => h,
                        Err(_) => return,
                    };
                    let msg1 = match crate::session::read_handshake_msg(
                        &mut stream,
                        Duration::from_secs(4),
                    )
                    .await
                    {
                        Ok(m) => m,
                        Err(_) => return,
                    };
                    if hs.read_msg1(&msg1).is_err() {
                        return;
                    }
                    let msg2_payload = HandshakeMsg2Payload {
                        nonce_r: rand::random(),
                        session_id: rand::random(),
                        app_ver: env!("CARGO_PKG_VERSION").to_string(),
                        device_class: self.local_device_class.lock().unwrap().clone(),
                        os: Some(std::env::consts::OS.to_string()),
                        os_version: self.local_os_version.lock().unwrap().clone(),
                        display_name: if vis == IncomingVisibility::Everyone {
                            Some(self.config.display_name.clone())
                        } else {
                            None
                        },
                    };
                    let mut msg2_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
                    let len2 = match hs.write_msg2(&msg2_payload, &mut msg2_buf) {
                        Ok(l) => l,
                        Err(_) => return,
                    };
                    if crate::session::write_handshake_msg(&mut stream, &msg2_buf[..len2])
                        .await
                        .is_err()
                    {
                        return;
                    }
                    let msg3 = match crate::session::read_handshake_msg(
                        &mut stream,
                        Duration::from_secs(4),
                    )
                    .await
                    {
                        Ok(m) => m,
                        Err(_) => return,
                    };
                    let outcome = match hs.read_msg3(&msg3) {
                        Ok(o) => o,
                        Err(_) => return,
                    };
                    if vis == IncomingVisibility::TrustedOnly {
                        let remote_pid = PeerId::from_public_key(&outcome.remote_static_pub);
                        let is_trusted = self
                            .trust_store
                            .lock()
                            .unwrap()
                            .get(&remote_pid)
                            .is_some_and(|r| r.level == TrustLevel::Trusted);
                        if !is_trusted {
                            debug!(
                                "Rejecting link speed test from untrusted peer in TrustedOnly mode"
                            );
                            return;
                        }
                    }

                    crate::session::tune_tcp_stream(&stream);
                    let mut framed = FramedRecordStream::new(stream, outcome.record_session);
                    let mut rx_bytes: u64 = 0;
                    let mut first_rx: Option<Instant> = None;
                    let deadline = Instant::now() + Duration::from_secs(15);
                    let max_bytes: u64 = LINK_TEST_MAX_BYTES.saturating_add(16 * 1024 * 1024);
                    let mut ack_sent = false;

                    while Instant::now() < deadline && rx_bytes < max_bytes {
                        let rem = deadline.saturating_duration_since(Instant::now());
                        match tokio::time::timeout(rem, framed.recv_frame_raw()).await {
                            Ok(Ok(Some((hdr, payload)))) => match hdr.ty {
                                pb_proto::frame::FrameType::Extension(EXT_LINK_TEST_DATA) => {
                                    if first_rx.is_none() {
                                        first_rx = Some(Instant::now());
                                    }
                                    rx_bytes = rx_bytes.saturating_add(payload.len() as u64);
                                }
                                pb_proto::frame::FrameType::Extension(EXT_LINK_TEST_DONE) => {
                                    let rx_ms = first_rx
                                        .map_or(1u64, |s| s.elapsed().as_millis().max(1) as u64);
                                    let mut ack = [0u8; 16];
                                    ack[..8].copy_from_slice(&rx_bytes.to_be_bytes());
                                    ack[8..16].copy_from_slice(&rx_ms.to_be_bytes());
                                    let ack_hdr = pb_proto::frame::FrameHeader {
                                        ty: pb_proto::frame::FrameType::Extension(
                                            EXT_LINK_TEST_DONE,
                                        ),
                                        flags: pb_proto::frame::FrameFlags::empty(),
                                        unit_id: 0,
                                        offset: rx_bytes,
                                        len: 16,
                                    };
                                    let _ = framed.send_frame(&ack_hdr, &ack).await;
                                    ack_sent = true;
                                    break;
                                }
                                _ => {}
                            },
                            _ => break,
                        }
                    }
                    if !ack_sent && rx_bytes >= max_bytes {
                        let rx_ms =
                            first_rx.map_or(1u64, |s| s.elapsed().as_millis().max(1) as u64);
                        let mut ack = [0u8; 16];
                        ack[..8].copy_from_slice(&rx_bytes.to_be_bytes());
                        ack[8..16].copy_from_slice(&rx_ms.to_be_bytes());
                        let ack_hdr = pb_proto::frame::FrameHeader {
                            ty: pb_proto::frame::FrameType::Extension(EXT_LINK_TEST_DONE),
                            flags: pb_proto::frame::FrameFlags::empty(),
                            unit_id: 0,
                            offset: rx_bytes,
                            len: 16,
                        };
                        let _ = framed.send_frame(&ack_hdr, &ack).await;
                    }
                    return;
                }

                // Primary control connection
                if self.limiter.check_admission_capacity().is_err() {
                    debug!(
                        "Admission limit reached; rejecting incoming session from {}",
                        remote_addr
                    );
                    return;
                }

                let pair_flag = if (dialer_hello.feature_bits & FEATURE_PAIR_ONLY) != 0 {
                    FEATURE_PAIR_ONLY
                } else {
                    0
                };
                let dummy_listener_hello = Hello {
                    proto_min: 1,
                    proto_max: 1,
                    role: TransportRole::Listener,
                    cipher_caps: pb_crypto::local_cipher_caps(),
                    feature_bits: FEATURE_ZSTD | pair_flag,
                    intent: dialer_hello.intent,
                    sas_commit: [0u8; 32],
                    hint: [0u8; 16],
                };

                if write_hello(&mut stream, &dummy_listener_hello)
                    .await
                    .is_err()
                {
                    debug!("Failed to write listener hello to {}", remote_addr);
                    return;
                }

                let negotiated = match negotiate(&dialer_hello, &dummy_listener_hello) {
                    Ok(n) => n,
                    Err(e) => {
                        debug!("Negotiation failed with {}: {}", remote_addr, e);
                        return;
                    }
                };

                // Wait for the first byte of Noise Msg1 before promoting into a full session.
                // Speculative Happy Eyeballs connect-race losers complete Hello and close
                // without ever sending Msg1; dropping them quietly here prevents spurious
                // SessionState::Failed / Auth events from disrupting the winning session.
                let mut msg1_peek = [0u8; 1];
                let got_msg1 = tokio::select! {
                    biased;
                    _ = self.cancel_token.cancelled() => return,
                    res = tokio::time::timeout(WHOLE_HANDSHAKE_TIMEOUT, stream.peek(&mut msg1_peek)) => {
                        matches!(res, Ok(Ok(n)) if n > 0)
                    }
                };
                if !got_msg1 {
                    debug!(
                        "Peer {} closed or timed out before Noise Msg1 (connect-race loser)",
                        remote_addr
                    );
                    return;
                }

                let session_handle = self.next_session_id.fetch_add(1, Ordering::SeqCst);
                let (sas_tx, sas_rx) = oneshot::channel();
                let (offer_tx, offer_rx) = oneshot::channel();
                let session_cancel = self.cancel_token.child_token();
                let telemetry = Arc::new(TransferTelemetry::new());
                let session_state = Arc::new(Mutex::new(SessionState::Handshaking));

                self.session_states
                    .lock()
                    .unwrap()
                    .insert(session_handle, Arc::clone(&session_state));
                self.session_sas_channels
                    .lock()
                    .unwrap()
                    .insert(session_handle, sas_tx);
                self.session_offer_channels
                    .lock()
                    .unwrap()
                    .insert(session_handle, offer_tx);
                self.session_cancel_tokens
                    .lock()
                    .unwrap()
                    .insert(session_handle, session_cancel.clone());
                if (dialer_hello.feature_bits & FEATURE_PAIR_ONLY) == 0 {
                    self.active_telemetry
                        .lock()
                        .unwrap()
                        .insert(session_handle, Arc::clone(&telemetry));
                }

                let primary_link = ConnectedLink {
                    stream,
                    candidate: CandidateAddr {
                        local_if_index: None,
                        local_if_name: None,
                        local_addr: None,
                        remote_addr,
                        link_class: LinkClass::Wifi5or6GHz,
                        est_bps: 100_000_000,
                    },
                    peer_hello: dialer_hello,
                    negotiated,
                    rtt: Duration::from_millis(5),
                    meta: LinkMeta {
                        class: LinkClass::Wifi5or6GHz,
                        local_if: None,
                        speed_bps: Some(100_000_000),
                        rtt: Duration::from_millis(5),
                        metered: false,
                    },
                };

                let ctx = SessionContext {
                    session_handle,
                    session_state,
                    identity: Arc::clone(&self.identity),
                    trust_store: Arc::clone(&self.trust_store),
                    qr_registry: Arc::clone(&self.qr_registry),
                    active_registry: Arc::clone(&self.active_registry),
                    limiter: Arc::clone(&self.limiter),
                    diagnostics: Arc::clone(&self.diagnostics),
                    blocked_keys: Arc::clone(&self.blocked_keys),
                    event_tx: self.event_tx.clone(),
                    progress_tx: self.progress_tx.clone(),
                    telemetry,
                    cancel_token: session_cancel.clone(),
                    sas_rx: Some(sas_rx),
                    offer_rx: Some(offer_rx),
                    recent_accepted_offers: Arc::clone(&self.recent_accepted_offers),
                    durability: self.config.durability,
                    local_device_class: self.local_device_class.lock().unwrap().clone(),
                    local_os_version: self.local_os_version.lock().unwrap().clone(),
                    session_path_stats: Arc::clone(&self.session_path_stats),
                    session_peer_device_class: Arc::clone(&self.session_peer_device_class),
                    session_peer_device_os: Arc::clone(&self.session_peer_device_os),
                    session_totals: Arc::clone(&self.session_totals),
                    session_telemetry_meta: Arc::clone(&self.session_telemetry_meta),
                    incoming_visibility: Arc::clone(&self.incoming_visibility),
                    clipboard_pending_dir: self.clipboard_pending_dir.lock().unwrap().clone(),
                };

                let default_dest = self.config.default_dest_dir.clone();
                self.session_dest_dirs.lock().unwrap().insert(
                    session_handle,
                    (default_dest.clone(), std::time::SystemTime::now()),
                );
                let default_policy = self.config.default_collision_policy;
                let display_name = self.config.display_name.clone();
                let num_data = self.config.num_data_connections;
                let event_tx_clone = self.event_tx.clone();
                let inner_clone = Arc::clone(&self);

                tokio::spawn(async move {
                    pre_auth_guard.defuse();
                    let result = {
                        let session_fut = execute_session(
                            ctx,
                            TransportRole::Listener,
                            DataRole::Receiver,
                            num_data,
                            primary_link,
                            dummy_listener_hello,
                            None,
                            None,
                            Vec::new(),
                            default_dest,
                            default_policy,
                            display_name,
                            None,
                            false,
                        );
                        tokio::select! {
                            biased;
                            _ = session_cancel.cancelled() => None,
                            res = AssertUnwindSafe(session_fut).catch_unwind() => Some(res),
                        }
                    };
                    if result.is_none() {
                        tokio::task::yield_now().await;
                    }
                    inner_clone.finalize_session(
                        session_handle,
                        result,
                        session_cancel.is_cancelled(),
                        event_tx_clone,
                    );
                });
            }
        }
    }

    fn remove_file_with_retry(path: &std::path::Path) {
        for attempt in 0..6 {
            match std::fs::remove_file(path) {
                Ok(()) => return,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) if attempt < 5 => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => return,
            }
        }
    }

    fn remove_recent_parts_recursive(
        dir: &std::path::Path,
        cutoff: std::time::SystemTime,
        depth: usize,
    ) {
        if depth > 64 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                Self::remove_recent_parts_recursive(&path, cutoff, depth + 1);
            } else if ft.is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name.ends_with(".pbpart") && name != ".peerbolt.journal" {
                        let is_recent = entry
                            .metadata()
                            .ok()
                            .and_then(|m| m.modified().ok())
                            .map(|m| m >= cutoff)
                            .unwrap_or(true);
                        if is_recent {
                            Self::remove_file_with_retry(&path);
                        }
                    }
                }
            }
        }
    }

    fn prune_empty_dirs_recursive(dir: &std::path::Path, is_root: bool, depth: usize) -> bool {
        if depth > 64 {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        let mut has_remaining = false;
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                has_remaining = true;
                continue;
            };
            if ft.is_symlink() {
                has_remaining = true;
                continue;
            }
            if ft.is_dir() {
                if !Self::prune_empty_dirs_recursive(&entry.path(), false, depth + 1) {
                    has_remaining = true;
                }
            } else {
                has_remaining = true;
            }
        }
        if !is_root && !has_remaining {
            return std::fs::remove_dir(dir).is_ok();
        }
        false
    }

    fn cleanup_session_partials(
        dest_dir: &std::path::Path,
        started_at: std::time::SystemTime,
        scoped_journal_dir: Option<&std::path::Path>,
    ) {
        let cutoff = started_at
            .checked_sub(Duration::from_secs(2))
            .unwrap_or(std::time::UNIX_EPOCH);
        if pb_storage::is_scoped_storage_root(dest_dir) {
            if let (Some(uri), Some(backend)) = (
                dest_dir.to_str(),
                pb_storage::active_scoped_storage_backend(),
            ) {
                let cutoff_secs = cutoff
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                if let Ok(entries) = backend.list_partials(uri) {
                    for entry in entries {
                        if entry.modified_unix_secs == 0 || entry.modified_unix_secs >= cutoff_secs
                        {
                            let _ = backend.delete_partial(uri, &entry.file_name);
                        }
                    }
                }
            }
            if let Some(jdir) = scoped_journal_dir {
                cleanup_orphan_scoped_journal(dest_dir, jdir);
            }
            return;
        }
        Self::remove_recent_parts_recursive(dest_dir, cutoff, 0);
        Self::prune_empty_dirs_recursive(dest_dir, true, 0);
        cleanup_orphan_journal_if_no_parts(dest_dir);
    }

    fn finalize_session(
        &self,
        session_handle: u32,
        result: Option<Result<Result<(), CoreError>, Box<dyn std::any::Any + Send>>>,
        was_cancelled: bool,
        event_tx: broadcast::Sender<EngineEvent>,
    ) {
        self.active_telemetry
            .lock()
            .unwrap()
            .remove(&session_handle);
        self.session_states.lock().unwrap().remove(&session_handle);
        self.session_path_stats
            .lock()
            .unwrap()
            .remove(&session_handle);
        self.session_sas_channels
            .lock()
            .unwrap()
            .remove(&session_handle);
        self.session_offer_channels
            .lock()
            .unwrap()
            .remove(&session_handle);
        self.session_cancel_tokens
            .lock()
            .unwrap()
            .remove(&session_handle);
        let delete_partial = self
            .session_delete_partial
            .lock()
            .unwrap()
            .remove(&session_handle)
            .unwrap_or(false);
        let dest_info = self
            .session_dest_dirs
            .lock()
            .unwrap()
            .remove(&session_handle);

        if was_cancelled && delete_partial {
            if let Some((dest_dir, started_at)) = dest_info {
                let scoped_journal_dir = {
                    let clip_dir = self.clipboard_pending_dir.lock().unwrap();
                    clip_dir
                        .parent()
                        .map(|p| p.join("journals"))
                        .unwrap_or_else(|| std::env::temp_dir().join("peerbolt_journals"))
                };
                Self::cleanup_session_partials(&dest_dir, started_at, Some(&scoped_journal_dir));
            }
        }

        // Prevent progress_tx from staying frozen on a non-terminal state (e.g. Handshaking)
        // after finalize_session removes this session from active_telemetry.
        let final_state = if was_cancelled {
            SessionState::Cancelled
        } else {
            match result.as_ref() {
                Some(Ok(Ok(()))) => SessionState::Completed,
                None | Some(Ok(Err(CoreError::Cancelled))) => SessionState::Cancelled,
                Some(Ok(Err(_)) | Err(_)) => SessionState::Failed,
            }
        };
        let next_progress = {
            let current = self.progress_tx.borrow();
            match current.as_ref() {
                Some(prev) if prev.session == session_handle => {
                    if prev.bytes_total > 0 || final_state == SessionState::Completed {
                        let mut done_tick = prev.clone();
                        done_tick.state = final_state;
                        done_tick.speed_bps = 0;
                        done_tick.eta_seconds = None;
                        Some(Some(done_tick))
                    } else {
                        Some(None)
                    }
                }
                _ => None,
            }
        };
        if let Some(tick_update) = next_progress {
            let _ = self.progress_tx.send(tick_update);
        }

        let Some(result) = result else {
            debug!(
                "Session {} aborted cleanly via cancellation",
                session_handle
            );
            return;
        };

        if was_cancelled {
            debug!("Session {} ended after cancellation", session_handle);
            return;
        }

        match result {
            Ok(Ok(())) => {
                debug!("Session {} completed cleanly", session_handle);
            }
            Ok(Err(CoreError::Cancelled)) => {
                debug!("Session {} cancelled by remote peer", session_handle);
                let _ = event_tx.send(EngineEvent::SessionStateChanged {
                    session: session_handle,
                    state: SessionState::Cancelled,
                    detail: Some("Cancelled by remote peer".into()),
                });
            }
            Ok(Err(err)) => {
                error!("Session {} error: {}", session_handle, err);
                self.diagnostics.record(
                    DiagnosticLevel::Error,
                    Some(session_handle),
                    "Session failed",
                    Some(err.to_string()),
                );
                let (wire_code, retryable) = match &err {
                    CoreError::Wire {
                        code, retryable, ..
                    } => (*code, *retryable),
                    CoreError::Auth(_) | CoreError::Handshake(_) => (WireErrorCode::Auth, false),
                    CoreError::Connection(_) => (WireErrorCode::Timeout, true),
                    CoreError::Limiter(_) => (WireErrorCode::Busy, true),
                    CoreError::Cancelled => (WireErrorCode::Cancelled, false),
                    CoreError::Storage(msg) => {
                        let lower = msg.to_ascii_lowercase();
                        if lower.contains("enospc")
                            || lower.contains("no space")
                            || lower.contains("disk full")
                        {
                            (WireErrorCode::NoSpace, false)
                        } else {
                            (WireErrorCode::Io, false)
                        }
                    }
                    CoreError::Transfer(msg) => {
                        let lower = msg.to_ascii_lowercase();
                        if lower.contains("timed out")
                            || lower.contains("timeout")
                            || lower.contains("connection reset")
                            || lower.contains("broken pipe")
                            || lower.contains("unexpected eof")
                        {
                            (WireErrorCode::Timeout, true)
                        } else {
                            (WireErrorCode::Protocol, false)
                        }
                    }
                    CoreError::SessionNotFound(_)
                    | CoreError::InvalidState(_)
                    | CoreError::Panic(_)
                    | CoreError::Other(_) => (WireErrorCode::Protocol, false),
                };
                let _ = event_tx.send(EngineEvent::Error {
                    session: Some(session_handle),
                    code: wire_code,
                    retryable,
                    message: err.to_string(),
                });
                let _ = event_tx.send(EngineEvent::SessionStateChanged {
                    session: session_handle,
                    state: SessionState::Failed,
                    detail: Some(err.to_string()),
                });
            }
            Err(panic_payload) => {
                let msg = if let Some(s) = panic_payload.downcast_ref::<&str>() {
                    (*s).to_string()
                } else if let Some(s) = panic_payload.downcast_ref::<String>() {
                    s.clone()
                } else {
                    "Unknown panic".to_string()
                };
                error!("Session {} caught panic: {}", session_handle, msg);
                self.diagnostics.record(
                    DiagnosticLevel::Error,
                    Some(session_handle),
                    "Session panicked",
                    Some(msg.clone()),
                );
                let _ = event_tx.send(EngineEvent::Error {
                    session: Some(session_handle),
                    code: WireErrorCode::Protocol,
                    retryable: false,
                    message: format!("Session panicked: {}", msg),
                });
                let _ = event_tx.send(EngineEvent::SessionStateChanged {
                    session: session_handle,
                    state: SessionState::Failed,
                    detail: Some(format!("Panicked: {}", msg)),
                });
            }
        }
    }
}

impl PeerboltEngine {
    /// Returns the local TCP listener port.
    pub fn local_port(&self) -> u16 {
        self.inner.local_port
    }

    /// Sets the live incoming visibility gate enforced right after Noise XX handshake.
    pub fn set_incoming_visibility(&self, mode: IncomingVisibility) {
        *self.inner.incoming_visibility.lock().unwrap() = mode;
    }

    /// Returns the current incoming visibility gate.
    pub fn incoming_visibility(&self) -> IncomingVisibility {
        *self.inner.incoming_visibility.lock().unwrap()
    }

    /// Returns the local 32-byte static public key.
    pub fn static_public_key(&self) -> [u8; 32] {
        *self.inner.identity.public_key()
    }

    /// Sets the internal ephemeral pending clipboard directory (e.g. `<app_cache>/clipboard_pending`).
    pub fn set_clipboard_pending_dir(&self, dir: PathBuf) {
        *self.inner.clipboard_pending_dir.lock().unwrap() = dir;
    }

    /// Returns the internal ephemeral pending clipboard directory.
    pub fn clipboard_pending_dir(&self) -> PathBuf {
        self.inner.clipboard_pending_dir.lock().unwrap().clone()
    }

    /// Removes expired files in `clipboard_pending/` older than `max_age` (default 15 minutes).
    pub fn sweep_expired_clipboard_pending(dir: &std::path::Path, max_age: Duration) -> usize {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        let now = SystemTime::now();
        let mut removed = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let modified = meta.modified().unwrap_or(now);
            let age = now.duration_since(modified).unwrap_or_default();
            if age >= max_age {
                if meta.is_dir() {
                    if std::fs::remove_dir_all(&path).is_ok() {
                        removed += 1;
                    }
                } else if std::fs::remove_file(&path).is_ok() {
                    removed += 1;
                }
            }
        }
        removed
    }

    /// Returns the derived 16-byte Peer ID of this device.
    pub fn peer_id(&self) -> PeerId {
        PeerId::from_public_key(&self.inner.identity.static_pub)
    }

    /// Subscribes to discrete engine events.
    pub fn subscribe_events(&self) -> broadcast::Receiver<EngineEvent> {
        self.inner.event_tx.subscribe()
    }

    /// Subscribes to the 10 Hz progress stream.
    pub fn subscribe_progress(&self) -> watch::Receiver<Option<ProgressTick>> {
        self.inner.progress_tx.subscribe()
    }

    /// Returns a reference to the trust store.
    pub fn trust_store(&self) -> Arc<Mutex<TrustStore>> {
        Arc::clone(&self.inner.trust_store)
    }

    /// Returns a reference to the diagnostics buffer.
    pub fn diagnostics(&self) -> Arc<DiagnosticsBuffer> {
        Arc::clone(&self.inner.diagnostics)
    }

    /// Sets the local device class advertised in Noise XX handshakes (e.g. `"phone"`, `"desktop"`).
    pub fn set_local_device_class(&self, device_class: impl Into<String>) {
        let dc = device_class.into();
        if !dc.is_empty() {
            *self.inner.local_device_class.lock().unwrap() = dc;
        }
    }

    /// Returns the authenticated remote peer `device_class` observed during a session's handshake.
    pub fn session_peer_device_class(&self, session_handle: u32) -> Option<String> {
        self.inner
            .session_peer_device_class
            .lock()
            .unwrap()
            .get(&session_handle)
            .cloned()
    }

    /// Returns the authenticated remote peer OS family observed during a session's handshake.
    pub fn session_peer_device_os(&self, session_handle: u32) -> Option<String> {
        self.inner
            .session_peer_device_os
            .lock()
            .unwrap()
            .get(&session_handle)
            .cloned()
    }

    /// Updates the coarse local OS version advertised in encrypted Noise XX handshakes.
    pub fn set_local_os_version(&self, os_version: Option<String>) {
        if let Some(v) = os_version.filter(|s| !s.trim().is_empty()) {
            *self.inner.local_os_version.lock().unwrap() = Some(v);
        }
    }

    /// Returns the rich per-session telemetry metadata snapshot recorded during handshake & transfer.
    pub fn session_telemetry_meta(&self, session_handle: u32) -> Option<SessionTelemetryMeta> {
        self.inner
            .session_telemetry_meta
            .lock()
            .unwrap()
            .get(&session_handle)
            .cloned()
    }

    /// Returns the final `(files_total, bytes_total)` snapshot recorded when a session completes.
    pub fn session_totals(&self, session_handle: u32) -> Option<(u32, u64)> {
        self.inner
            .session_totals
            .lock()
            .unwrap()
            .get(&session_handle)
            .copied()
    }

    /// Returns a reference to the pre-auth limiter.
    pub fn limiter(&self) -> Arc<PreAuthLimiter> {
        Arc::clone(&self.inner.limiter)
    }

    /// Generates a single-use QR pairing payload for wireless hotspot or direct pairing (§4.8, §5.5).
    pub fn generate_pairing_qr(
        &self,
        ssid: &str,
        psk: &str,
        security: WifiSecurity,
        ip: IpAddr,
        ttl_secs: u64,
    ) -> QrPairingPayload {
        let pair_nonce: [u8; 16] = rand::random();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let exp = now + ttl_secs;

        self.inner
            .qr_registry
            .lock()
            .unwrap()
            .register(pair_nonce, exp);
        let host_pub_hash: [u8; 32] = *blake3::hash(&self.inner.identity.static_pub).as_bytes();

        QrPairingPayload {
            version: 1,
            ssid: ssid.to_string(),
            psk: psk.to_string(),
            sec: security,
            ip: ip.to_string(),
            port: self.local_port(),
            host_pub_hash,
            pair_nonce,
            exp,
        }
    }

    /// Starts an asynchronous sender session targeting the specified peer candidate addresses (§9.1).
    pub async fn send_files(
        &self,
        candidates: Vec<CandidateAddr>,
        source_roots: Vec<PathBuf>,
        qr_payload: Option<QrPairingPayload>,
    ) -> Result<u32, CoreError> {
        self.send_files_with_offer_id(candidates, source_roots, qr_payload, None)
            .await
    }

    /// Automatically resumes a dropped transfer by re-dialing with the specified `offer_id` (§6.12).
    pub async fn resume_transfer(
        &self,
        candidates: Vec<CandidateAddr>,
        source_roots: Vec<PathBuf>,
        offer_id: [u8; 16],
    ) -> Result<u32, CoreError> {
        let _ = self.inner.event_tx.send(EngineEvent::SessionStateChanged {
            session: 0,
            state: SessionState::Reconnecting,
            detail: Some("Auto-resuming session with existing offer_id".into()),
        });
        self.send_files_with_offer_id(candidates, source_roots, None, Some(offer_id))
            .await
    }

    /// Starts an asynchronous sender session from heterogeneous zero-copy inputs
    /// (local paths, owned Unix file descriptors, and in-memory blobs).
    pub async fn send_inputs(
        &self,
        candidates: Vec<CandidateAddr>,
        source_inputs: Vec<SourceInput>,
        qr_payload: Option<QrPairingPayload>,
    ) -> Result<u32, CoreError> {
        self.send_inputs_with_offer_id(candidates, source_inputs, qr_payload, None)
            .await
    }

    /// Starts an asynchronous sender session with an optional explicit offer ID for reconnect-as-resume (§6.12).
    pub async fn send_files_with_offer_id(
        &self,
        candidates: Vec<CandidateAddr>,
        source_roots: Vec<PathBuf>,
        qr_payload: Option<QrPairingPayload>,
        offer_id: Option<[u8; 16]>,
    ) -> Result<u32, CoreError> {
        let inputs = source_roots.into_iter().map(SourceInput::Path).collect();
        self.send_inputs_with_offer_id(candidates, inputs, qr_payload, offer_id)
            .await
    }

    /// Starts an asynchronous sender session from zero-copy [`SourceInput`] items with an optional explicit offer ID.
    pub async fn send_inputs_with_offer_id(
        &self,
        candidates: Vec<CandidateAddr>,
        source_inputs: Vec<SourceInput>,
        qr_payload: Option<QrPairingPayload>,
        offer_id: Option<[u8; 16]>,
    ) -> Result<u32, CoreError> {
        self.send_inputs_with_options(candidates, source_inputs, qr_payload, offer_id, false)
            .await
    }

    /// Starts an asynchronous sender session with explicit clipboard tagging.
    pub async fn send_inputs_with_options(
        &self,
        mut candidates: Vec<CandidateAddr>,
        source_inputs: Vec<SourceInput>,
        qr_payload: Option<QrPairingPayload>,
        offer_id: Option<[u8; 16]>,
        is_clipboard: bool,
    ) -> Result<u32, CoreError> {
        if source_inputs.is_empty() {
            return Err(CoreError::Other("Source inputs cannot be empty".into()));
        }

        if candidates.is_empty() {
            if let Some(ref qr) = qr_payload {
                let remote_addr: SocketAddr = format!("{}:{}", qr.ip, qr.port)
                    .parse()
                    .map_err(|e| CoreError::Connection(format!("Invalid QR IP/port: {e}")))?;
                candidates.push(CandidateAddr {
                    local_if_index: None,
                    local_if_name: None,
                    local_addr: None,
                    remote_addr,
                    link_class: LinkClass::Wifi5or6GHz,
                    est_bps: 100_000_000,
                });
            } else {
                return Err(CoreError::Connection(
                    "No candidate addresses or QR provided".into(),
                ));
            }
        }

        let session_handle = self.inner.next_session_id.fetch_add(1, Ordering::SeqCst);
        let _ = self.inner.event_tx.send(EngineEvent::SessionStateChanged {
            session: session_handle,
            state: SessionState::Connecting,
            detail: None,
        });

        let nonce_i: [u8; 16] = rand::random();
        let commit = sas_commit(&self.inner.identity.static_pub, &nonce_i);

        let dialer_hello = Hello {
            proto_min: 1,
            proto_max: 1,
            role: TransportRole::Dialer,
            cipher_caps: pb_crypto::local_cipher_caps(),
            feature_bits: FEATURE_ZSTD,
            intent: if qr_payload.is_some() {
                HelloIntent::QrPair
            } else {
                HelloIntent::Normal
            },
            sas_commit: commit,
            hint: [0u8; 16],
        };

        let race_options = RaceOptions {
            dialer_hello: Some(dialer_hello),
            hello_timeout: HELLO_TIMEOUT,
            stagger_interval: Duration::from_millis(50),
            max_stagger: Duration::from_millis(400),
        };

        let connected_link = match connect_race_with_options(
            &candidates,
            Duration::from_secs(4),
            race_options,
        )
        .await
        {
            Ok(link) => link,
            Err(e) => {
                let _ = self.inner.event_tx.send(EngineEvent::SessionStateChanged {
                    session: session_handle,
                    state: SessionState::Failed,
                    detail: Some(format!("Connection failed: {e}")),
                });
                return Err(e.into());
            }
        };

        let (sas_tx, sas_rx) = oneshot::channel();
        let session_cancel = self.inner.cancel_token.child_token();
        let telemetry = Arc::new(TransferTelemetry::new());
        let session_state = Arc::new(Mutex::new(SessionState::Connecting));

        self.inner
            .session_states
            .lock()
            .unwrap()
            .insert(session_handle, Arc::clone(&session_state));
        self.inner
            .session_sas_channels
            .lock()
            .unwrap()
            .insert(session_handle, sas_tx);
        self.inner
            .session_cancel_tokens
            .lock()
            .unwrap()
            .insert(session_handle, session_cancel.clone());
        self.inner
            .active_telemetry
            .lock()
            .unwrap()
            .insert(session_handle, Arc::clone(&telemetry));

        let ctx = SessionContext {
            session_handle,
            session_state,
            identity: Arc::clone(&self.inner.identity),
            trust_store: Arc::clone(&self.inner.trust_store),
            qr_registry: Arc::clone(&self.inner.qr_registry),
            active_registry: Arc::clone(&self.inner.active_registry),
            limiter: Arc::clone(&self.inner.limiter),
            diagnostics: Arc::clone(&self.inner.diagnostics),
            blocked_keys: Arc::clone(&self.inner.blocked_keys),
            event_tx: self.inner.event_tx.clone(),
            progress_tx: self.inner.progress_tx.clone(),
            telemetry,
            cancel_token: session_cancel.clone(),
            sas_rx: Some(sas_rx),
            offer_rx: None,
            recent_accepted_offers: Arc::clone(&self.inner.recent_accepted_offers),
            durability: self.inner.config.durability,
            local_device_class: self.inner.local_device_class.lock().unwrap().clone(),
            local_os_version: self.inner.local_os_version.lock().unwrap().clone(),
            session_path_stats: Arc::clone(&self.inner.session_path_stats),
            session_peer_device_class: Arc::clone(&self.inner.session_peer_device_class),
            session_peer_device_os: Arc::clone(&self.inner.session_peer_device_os),
            session_totals: Arc::clone(&self.inner.session_totals),
            session_telemetry_meta: Arc::clone(&self.inner.session_telemetry_meta),
            incoming_visibility: Arc::clone(&self.inner.incoming_visibility),
            clipboard_pending_dir: self.inner.clipboard_pending_dir.lock().unwrap().clone(),
        };

        let display_name = self.inner.config.display_name.clone();
        let num_data = self.inner.config.num_data_connections;
        let event_tx_clone = self.inner.event_tx.clone();
        let inner_clone = Arc::clone(&self.inner);

        tokio::spawn(async move {
            let result = {
                let session_fut = execute_session(
                    ctx,
                    TransportRole::Dialer,
                    DataRole::Sender,
                    num_data,
                    connected_link,
                    dialer_hello,
                    Some(nonce_i),
                    qr_payload,
                    source_inputs,
                    PathBuf::new(),
                    CollisionPolicy::AutoRename,
                    display_name,
                    offer_id,
                    is_clipboard,
                );
                tokio::select! {
                    biased;
                    _ = session_cancel.cancelled() => None,
                    res = AssertUnwindSafe(session_fut).catch_unwind() => Some(res),
                }
            };
            if result.is_none() {
                tokio::task::yield_now().await;
            }
            inner_clone.finalize_session(
                session_handle,
                result,
                session_cancel.is_cancelled(),
                event_tx_clone,
            );
        });

        Ok(session_handle)
    }

    /// Probes candidate addresses to verify reachability, RTT, and peer identity without popups.
    pub async fn probe_peer(
        &self,
        candidates: Vec<CandidateAddr>,
        timeout: Duration,
    ) -> Result<PeerProbeResult, CoreError> {
        if candidates.is_empty() {
            return Err(CoreError::Connection(
                "No candidate addresses provided".into(),
            ));
        }

        let nonce_i: [u8; 16] = rand::random();
        let commit = sas_commit(&self.inner.identity.static_pub, &nonce_i);
        let dialer_hello = Hello {
            proto_min: 1,
            proto_max: 1,
            role: TransportRole::Dialer,
            cipher_caps: pb_crypto::local_cipher_caps(),
            feature_bits: FEATURE_ZSTD | FEATURE_PROBE_ONLY,
            intent: HelloIntent::Normal,
            sas_commit: commit,
            hint: [0u8; 16],
        };
        let effective_timeout = timeout.clamp(Duration::from_millis(500), Duration::from_secs(10));
        let race_options = RaceOptions {
            dialer_hello: Some(dialer_hello),
            hello_timeout: effective_timeout,
            stagger_interval: Duration::from_millis(50),
            max_stagger: Duration::from_millis(300),
        };

        let mut link = connect_race_with_options(&candidates, effective_timeout, race_options)
            .await
            .map_err(CoreError::from)?;

        let negotiated = negotiate(&dialer_hello, &link.peer_hello)?;
        let prologue = control_prologue(&dialer_hello.encode(), &link.peer_hello.encode());
        let mut hs = ControlDialerHandshake::new(
            &self.inner.identity.static_sk,
            negotiated.cipher_suite,
            &prologue,
        )?;

        let mut msg1_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
        let len1 = hs.write_msg1(&mut msg1_buf)?;
        crate::session::write_handshake_msg(&mut link.stream, &msg1_buf[..len1]).await?;

        let msg2_bytes =
            crate::session::read_handshake_msg(&mut link.stream, effective_timeout).await?;
        let (msg2, remote_static_pub) = hs.read_msg2(&msg2_bytes)?;
        let peer_id = PeerId::from_public_key(&remote_static_pub);

        let (trust_level, stored_name) = {
            let store = self.inner.trust_store.lock().unwrap();
            match store.get(&peer_id) {
                Some(rec) => (rec.level, Some(rec.last_display_name.clone())),
                None => (TrustLevel::Unknown, None),
            }
        };

        let visibility_restricted =
            msg2.display_name.is_none() && trust_level != TrustLevel::Trusted;
        let display_name = msg2
            .display_name
            .filter(|s| !s.trim().is_empty())
            .or_else(|| stored_name.filter(|s| !s.trim().is_empty()));

        Ok(PeerProbeResult {
            resolved_addr: link.candidate.remote_addr,
            rtt_ms: link.rtt.as_millis().clamp(1, u16::MAX as u128) as u16,
            peer_id,
            display_name,
            device_class: msg2.device_class,
            device_os: msg2.os,
            os_version: msg2.os_version,
            app_version: msg2.app_ver,
            trust_level,
            visibility_restricted,
        })
    }

    /// Runs an authenticated, zero-disk-I/O memory-only link speed test against a peer (#41c / B10).
    pub async fn test_link_speed(
        &self,
        candidates: Vec<CandidateAddr>,
        duration: Duration,
    ) -> Result<LinkSpeedTestResult, CoreError> {
        if candidates.is_empty() {
            return Err(CoreError::Connection(
                "No candidate addresses provided".into(),
            ));
        }
        let test_duration = duration.clamp(Duration::from_secs(1), Duration::from_secs(10));
        let connect_timeout = Duration::from_secs(5);

        let nonce_i: [u8; 16] = rand::random();
        let commit = sas_commit(&self.inner.identity.static_pub, &nonce_i);
        let dialer_hello = Hello {
            proto_min: 1,
            proto_max: 1,
            role: TransportRole::Dialer,
            cipher_caps: pb_crypto::local_cipher_caps(),
            feature_bits: FEATURE_ZSTD | FEATURE_LINK_TEST,
            intent: HelloIntent::Normal,
            sas_commit: commit,
            hint: [0u8; 16],
        };
        let race_options = RaceOptions {
            dialer_hello: Some(dialer_hello),
            hello_timeout: connect_timeout,
            stagger_interval: Duration::from_millis(50),
            max_stagger: Duration::from_millis(300),
        };

        let mut link = connect_race_with_options(&candidates, connect_timeout, race_options)
            .await
            .map_err(CoreError::from)?;

        if (link.peer_hello.feature_bits & FEATURE_LINK_TEST) == 0 {
            return Err(CoreError::Connection(
                "Remote peer does not support in-app link speed test yet".into(),
            ));
        }

        let negotiated = negotiate(&dialer_hello, &link.peer_hello)?;
        let cipher_name = match negotiated.cipher_suite {
            pb_proto::hello::CipherSuite::Aes256Gcm => "AES-256-GCM",
            pb_proto::hello::CipherSuite::ChaCha20Poly1305 => "ChaCha20-Poly1305",
        }
        .to_string();

        let prologue = control_prologue(&dialer_hello.encode(), &link.peer_hello.encode());
        let mut hs = ControlDialerHandshake::new(
            &self.inner.identity.static_sk,
            negotiated.cipher_suite,
            &prologue,
        )?;

        let mut msg1_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
        let len1 = hs.write_msg1(&mut msg1_buf)?;
        crate::session::write_handshake_msg(&mut link.stream, &msg1_buf[..len1]).await?;

        let msg2_bytes =
            crate::session::read_handshake_msg(&mut link.stream, connect_timeout).await?;
        let (msg2, remote_static_pub) = hs.read_msg2(&msg2_bytes)?;
        let peer_id = PeerId::from_public_key(&remote_static_pub);
        let stored_name = self
            .inner
            .trust_store
            .lock()
            .unwrap()
            .get(&peer_id)
            .map(|r| r.last_display_name.clone());
        let peer_name = msg2
            .display_name
            .filter(|s| !s.trim().is_empty())
            .or_else(|| stored_name.filter(|s| !s.trim().is_empty()));

        let msg3_payload = pb_crypto::noise::HandshakeMsg3Payload {
            nonce_i,
            pair_nonce: None,
            app_ver: env!("CARGO_PKG_VERSION").to_string(),
            device_class: self.inner.local_device_class.lock().unwrap().clone(),
            display_name: self.inner.config.display_name.clone(),
            os: Some(std::env::consts::OS.to_string()),
            os_version: self.inner.local_os_version.lock().unwrap().clone(),
        };
        let mut msg3_buf = [0u8; MAX_HANDSHAKE_MSG_LEN];
        let (len3, outcome) = hs.write_msg3(&msg3_payload, &mut msg3_buf)?;
        crate::session::write_handshake_msg(&mut link.stream, &msg3_buf[..len3]).await?;

        crate::session::tune_tcp_stream(&link.stream);
        let tcp_before = pb_net::tcp_info::sample_tcp_info(&link.stream);
        let mut framed = FramedRecordStream::new(link.stream, outcome.record_session);

        let chunk = vec![0x5Au8; 256 * 1024];
        let data_hdr = pb_proto::frame::FrameHeader {
            ty: pb_proto::frame::FrameType::Extension(EXT_LINK_TEST_DATA),
            flags: pb_proto::frame::FrameFlags::empty(),
            unit_id: 0,
            offset: 0,
            len: chunk.len() as u32,
        };

        let start = Instant::now();
        let mut sent_bytes: u64 = 0;
        loop {
            framed.send_frame(&data_hdr, &chunk).await?;
            sent_bytes = sent_bytes.saturating_add(chunk.len() as u64);
            if start.elapsed() >= test_duration || sent_bytes >= LINK_TEST_MAX_BYTES {
                break;
            }
        }

        let done_hdr = pb_proto::frame::FrameHeader {
            ty: pb_proto::frame::FrameType::Extension(EXT_LINK_TEST_DONE),
            flags: pb_proto::frame::FrameFlags::empty(),
            unit_id: 0,
            offset: sent_bytes,
            len: 0,
        };
        framed.send_frame(&done_hdr, &[]).await?;

        let mut confirmed_bytes = sent_bytes;
        if let Ok(Ok(Some((ack_hdr, ack_payload)))) =
            tokio::time::timeout(Duration::from_secs(5), framed.recv_frame_raw()).await
        {
            if ack_hdr.ty == pb_proto::frame::FrameType::Extension(EXT_LINK_TEST_DONE)
                && ack_payload.len() >= 8
            {
                confirmed_bytes = u64::from_be_bytes(ack_payload[..8].try_into().unwrap());
            }
        }

        let elapsed_ms = start.elapsed().as_millis().max(1) as u64;
        let tcp_after = pb_net::tcp_info::sample_tcp_info(framed.get_ref());
        let throughput_bps =
            ((u128::from(confirmed_bytes) * 8 * 1000) / u128::from(elapsed_ms)) as u64;

        let tcp_retransmits = match (&tcp_before, &tcp_after) {
            (Some(b), Some(a)) => Some(a.total_retrans.saturating_sub(b.total_retrans)),
            (None, Some(a)) => Some(a.total_retrans),
            _ => None,
        };

        Ok(LinkSpeedTestResult {
            resolved_addr: link.candidate.remote_addr,
            peer_name,
            cipher_suite: cipher_name,
            rtt_ms: link.rtt.as_millis().clamp(1, u16::MAX as u128) as u16,
            bytes_transferred: confirmed_bytes,
            duration_ms: elapsed_ms,
            throughput_bps,
            kernel_rtt_us: tcp_after.as_ref().map(|t| t.rtt_us),
            tcp_retransmits,
            snd_cwnd: tcp_after.as_ref().map(|t| t.snd_cwnd),
            delivery_rate_bps: tcp_after
                .as_ref()
                .map(|t| t.delivery_rate_bps)
                .filter(|&v| v > 0),
        })
    }

    /// Starts a zero-file mutual SAS pairing session that promotes both peers to `Trusted`.
    pub async fn pair_peer(
        &self,
        mut candidates: Vec<CandidateAddr>,
        qr_payload: Option<QrPairingPayload>,
    ) -> Result<u32, CoreError> {
        if candidates.is_empty() {
            if let Some(ref qr) = qr_payload {
                let remote_addr: SocketAddr = format!("{}:{}", qr.ip, qr.port)
                    .parse()
                    .map_err(|e| CoreError::Connection(format!("Invalid QR IP/port: {e}")))?;
                candidates.push(CandidateAddr {
                    local_if_index: None,
                    local_if_name: None,
                    local_addr: None,
                    remote_addr,
                    link_class: LinkClass::Wifi5or6GHz,
                    est_bps: 100_000_000,
                });
            } else {
                return Err(CoreError::Connection(
                    "No candidate addresses or QR provided".into(),
                ));
            }
        }

        let session_handle = self.inner.next_session_id.fetch_add(1, Ordering::SeqCst);
        let _ = self.inner.event_tx.send(EngineEvent::SessionStateChanged {
            session: session_handle,
            state: SessionState::Connecting,
            detail: Some("Pairing".into()),
        });

        let nonce_i: [u8; 16] = rand::random();
        let commit = sas_commit(&self.inner.identity.static_pub, &nonce_i);
        let dialer_hello = Hello {
            proto_min: 1,
            proto_max: 1,
            role: TransportRole::Dialer,
            cipher_caps: pb_crypto::local_cipher_caps(),
            feature_bits: FEATURE_ZSTD | FEATURE_PAIR_ONLY,
            intent: if qr_payload.is_some() {
                HelloIntent::QrPair
            } else {
                HelloIntent::Normal
            },
            sas_commit: commit,
            hint: [0u8; 16],
        };

        let race_options = RaceOptions {
            dialer_hello: Some(dialer_hello),
            hello_timeout: HELLO_TIMEOUT,
            stagger_interval: Duration::from_millis(50),
            max_stagger: Duration::from_millis(400),
        };

        let connected_link = match connect_race_with_options(
            &candidates,
            Duration::from_secs(4),
            race_options,
        )
        .await
        {
            Ok(link) => link,
            Err(e) => {
                let _ = self.inner.event_tx.send(EngineEvent::SessionStateChanged {
                    session: session_handle,
                    state: SessionState::Failed,
                    detail: Some(format!("Connection failed: {e}")),
                });
                return Err(e.into());
            }
        };

        let (sas_tx, sas_rx) = oneshot::channel();
        let session_cancel = self.inner.cancel_token.child_token();
        let telemetry = Arc::new(TransferTelemetry::new());
        let session_state = Arc::new(Mutex::new(SessionState::Handshaking));

        self.inner
            .session_states
            .lock()
            .unwrap()
            .insert(session_handle, Arc::clone(&session_state));
        self.inner
            .session_sas_channels
            .lock()
            .unwrap()
            .insert(session_handle, sas_tx);
        self.inner
            .session_cancel_tokens
            .lock()
            .unwrap()
            .insert(session_handle, session_cancel.clone());

        let ctx = SessionContext {
            session_handle,
            session_state,
            identity: Arc::clone(&self.inner.identity),
            trust_store: Arc::clone(&self.inner.trust_store),
            qr_registry: Arc::clone(&self.inner.qr_registry),
            active_registry: Arc::clone(&self.inner.active_registry),
            limiter: Arc::clone(&self.inner.limiter),
            diagnostics: Arc::clone(&self.inner.diagnostics),
            blocked_keys: Arc::clone(&self.inner.blocked_keys),
            event_tx: self.inner.event_tx.clone(),
            progress_tx: self.inner.progress_tx.clone(),
            telemetry,
            cancel_token: session_cancel.clone(),
            sas_rx: Some(sas_rx),
            offer_rx: None,
            recent_accepted_offers: Arc::clone(&self.inner.recent_accepted_offers),
            durability: self.inner.config.durability,
            local_device_class: self.inner.local_device_class.lock().unwrap().clone(),
            local_os_version: self.inner.local_os_version.lock().unwrap().clone(),
            session_path_stats: Arc::clone(&self.inner.session_path_stats),
            session_peer_device_class: Arc::clone(&self.inner.session_peer_device_class),
            session_peer_device_os: Arc::clone(&self.inner.session_peer_device_os),
            session_totals: Arc::clone(&self.inner.session_totals),
            session_telemetry_meta: Arc::clone(&self.inner.session_telemetry_meta),
            incoming_visibility: Arc::clone(&self.inner.incoming_visibility),
            clipboard_pending_dir: self.inner.clipboard_pending_dir.lock().unwrap().clone(),
        };

        let display_name = self.inner.config.display_name.clone();
        let num_data = self.inner.config.num_data_connections;
        let event_tx_clone = self.inner.event_tx.clone();
        let inner_clone = Arc::clone(&self.inner);

        tokio::spawn(async move {
            let result = {
                let session_fut = execute_session(
                    ctx,
                    TransportRole::Dialer,
                    DataRole::Sender,
                    num_data,
                    connected_link,
                    dialer_hello,
                    Some(nonce_i),
                    qr_payload,
                    Vec::new(),
                    PathBuf::new(),
                    CollisionPolicy::AutoRename,
                    display_name,
                    None,
                    false,
                );
                tokio::select! {
                    biased;
                    _ = session_cancel.cancelled() => None,
                    res = AssertUnwindSafe(session_fut).catch_unwind() => Some(res),
                }
            };
            if result.is_none() {
                tokio::task::yield_now().await;
            }
            inner_clone.finalize_session(
                session_handle,
                result,
                session_cancel.is_cancelled(),
                event_tx_clone,
            );
        });

        Ok(session_handle)
    }

    /// Submits user SAS confirmation for the designated session (§9.1).
    pub fn confirm_sas(&self, session_handle: u32, matches: bool) -> Result<(), CoreError> {
        let mut channels = self.inner.session_sas_channels.lock().unwrap();
        if let Some(tx) = channels.remove(&session_handle) {
            let _ = tx.send(matches);
            Ok(())
        } else {
            Err(CoreError::SessionNotFound(session_handle))
        }
    }

    /// Submits user decision on an incoming file transfer offer (§9.1).
    pub fn respond_to_offer(
        &self,
        session_handle: u32,
        accept: bool,
        dest_dir: Option<PathBuf>,
        collision_policy: CollisionPolicy,
    ) -> Result<(), CoreError> {
        if accept {
            if let Some(ref custom_dir) = dest_dir {
                self.inner.session_dest_dirs.lock().unwrap().insert(
                    session_handle,
                    (custom_dir.clone(), std::time::SystemTime::now()),
                );
            }
        }
        let mut channels = self.inner.session_offer_channels.lock().unwrap();
        if let Some(tx) = channels.remove(&session_handle) {
            let _ = tx.send(OfferDecision {
                accept,
                dest_dir,
                collision_policy,
                auto_accept_policy: None,
            });
            Ok(())
        } else {
            Err(CoreError::SessionNotFound(session_handle))
        }
    }

    /// Cancels an active session by local session handle (§9.1, §9.3).
    pub fn cancel_session(
        &self,
        session_handle: u32,
        delete_partial: bool,
    ) -> Result<(), CoreError> {
        self.inner
            .session_delete_partial
            .lock()
            .unwrap()
            .insert(session_handle, delete_partial);
        let cancelled_token = self
            .inner
            .session_cancel_tokens
            .lock()
            .unwrap()
            .get(&session_handle)
            .cloned();
        if let Some(token) = cancelled_token {
            if let Some(st) = self
                .inner
                .session_states
                .lock()
                .unwrap()
                .get(&session_handle)
            {
                *st.lock().unwrap() = SessionState::Cancelled;
            }
            token.cancel();
            let _ = self.inner.event_tx.send(EngineEvent::SessionStateChanged {
                session: session_handle,
                state: SessionState::Cancelled,
                detail: Some("User cancelled session".into()),
            });
            Ok(())
        } else {
            Err(CoreError::SessionNotFound(session_handle))
        }
    }

    /// Gracefully shuts down the engine, stopping the listener and all running sessions.
    pub fn shutdown(&self) {
        self.inner.cancel_token.cancel();
    }

    /// Gracefully shuts down the engine and awaits the accept loop so the bound TCP listener
    /// socket is closed before any subsequent restart attempts to rebind the same port.
    pub async fn shutdown_and_wait(&self) {
        self.inner.cancel_token.cancel();
        let handle = self.inner.accept_task.lock().unwrap().take();
        if let Some(h) = handle {
            let _ = tokio::time::timeout(Duration::from_secs(2), h).await;
        }
        let conn_tasks = std::mem::take(&mut *self.inner.active_conn_tasks.lock().unwrap());
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        for mut h in conn_tasks {
            let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
            if rem.is_zero() || tokio::time::timeout(rem, &mut h).await.is_err() {
                h.abort();
            }
        }
    }
}

fn has_any_part_files_recursive(dir: &std::path::Path, depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if has_any_part_files_recursive(&entry.path(), depth + 1) {
                return true;
            }
        } else if ft.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.ends_with(".pbpart") && n != ".peerbolt.journal")
        {
            return true;
        }
    }
    false
}

/// Resolves the transfer resume journal path for `dest_dir`.
///
/// For virtual Android Scoped Storage roots (`mediastore://...` / `content://...`),
/// stores the journal in app-private `scoped_journal_dir` so public folders never get
/// hidden `.peerbolt.journal` files.
pub fn resolve_journal_path(
    dest_dir: &std::path::Path,
    scoped_journal_dir: &std::path::Path,
) -> PathBuf {
    if pb_storage::is_scoped_storage_root(dest_dir) {
        let _ = std::fs::create_dir_all(scoped_journal_dir);
        let hash = blake3::hash(dest_dir.to_string_lossy().as_bytes());
        let hex_prefix = &hash.to_hex()[..16];
        scoped_journal_dir.join(format!("scoped_{hex_prefix}.peerbolt.journal"))
    } else {
        dest_dir.join(".peerbolt.journal")
    }
}

/// Removes `.peerbolt.journal` from `dest_dir` when zero `.part` files remain recursively.
pub(crate) fn cleanup_orphan_journal_if_no_parts(dest_dir: &std::path::Path) {
    if pb_storage::is_scoped_storage_root(dest_dir) {
        return;
    }
    let journal_path = dest_dir.join(".peerbolt.journal");
    if !journal_path.exists() {
        return;
    }
    if !has_any_part_files_recursive(dest_dir, 0) {
        let _ = std::fs::remove_file(&journal_path);
    }
}

/// Removes an app-private scoped journal file when zero partial transfers remain under `dest_dir`.
pub(crate) fn cleanup_orphan_scoped_journal(
    dest_dir: &std::path::Path,
    scoped_journal_dir: &std::path::Path,
) {
    if !pb_storage::is_scoped_storage_root(dest_dir) {
        cleanup_orphan_journal_if_no_parts(dest_dir);
        return;
    }
    let Some(uri) = dest_dir.to_str() else {
        return;
    };
    let Some(backend) = pb_storage::active_scoped_storage_backend() else {
        return;
    };
    let Ok(list) = backend.list_partials(uri) else {
        return;
    };
    if list.is_empty() {
        let jpath = resolve_journal_path(dest_dir, scoped_journal_dir);
        if jpath.exists() {
            let _ = std::fs::remove_file(&jpath);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_launch_hygiene_keeps_partials_and_removes_orphan_journal() {
        let base = std::env::temp_dir().join(format!(
            "peerbolt_orphan_journal_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let nested = base.join("folder_a").join("sub");
        std::fs::create_dir_all(&nested).unwrap();

        let part_file = nested.join("video.mkv.pbpart");
        let keep_file = base.join("finished.txt");
        let journal = base.join(".peerbolt.journal");
        std::fs::write(&part_file, b"partial-data").unwrap();
        std::fs::write(&keep_file, b"done").unwrap();
        std::fs::write(&journal, b"journal-bytes").unwrap();

        // 1. While any .part file exists, both the .part file and journal stay intact
        cleanup_orphan_journal_if_no_parts(&base);
        assert!(part_file.exists());
        assert!(journal.exists());

        // 2. Once user deletes the .part file, orphan journal is removed safely
        std::fs::remove_file(&part_file).unwrap();
        cleanup_orphan_journal_if_no_parts(&base);
        assert!(!journal.exists());
        assert!(keep_file.exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_cleanup_session_partials_prunes_empty_nested_dirs_and_keeps_nonempty() {
        let base = std::env::temp_dir().join(format!(
            "peerbolt_prune_empty_dirs_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let empty_tree = base.join("folder_a").join("sub_empty");
        let keep_tree = base.join("folder_b").join("sub_keep");
        std::fs::create_dir_all(&empty_tree).unwrap();
        std::fs::create_dir_all(&keep_tree).unwrap();

        let started_at = std::time::SystemTime::now();
        let part_a = empty_tree.join("clip.mp4.pbpart");
        let part_b = keep_tree.join("clip2.mp4.pbpart");
        let finalized = keep_tree.join("done.txt");
        let journal = base.join(".peerbolt.journal");
        std::fs::write(&part_a, b"partial-a").unwrap();
        std::fs::write(&part_b, b"partial-b").unwrap();
        std::fs::write(&finalized, b"keep-me").unwrap();
        std::fs::write(&journal, b"journal").unwrap();

        EngineInner::cleanup_session_partials(&base, started_at, None);

        assert!(!part_a.exists());
        assert!(!part_b.exists());
        assert!(!empty_tree.exists(), "empty nested subdir should be pruned");
        assert!(
            !base.join("folder_a").exists(),
            "empty parent folder should be pruned"
        );
        assert!(keep_tree.exists(), "non-empty subdir must be preserved");
        assert!(finalized.exists(), "completed file must be preserved");
        assert!(!journal.exists(), "orphan journal must be removed");
        assert!(base.exists(), "destination root must never be removed");

        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod listener_lifecycle_tests {
    use super::*;

    #[tokio::test]
    async fn test_shutdown_and_wait_releases_listener_port_immediately() {
        let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let cfg = EngineConfig {
            listen_port: port,
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            ..Default::default()
        };

        let engine1 = PeerboltEngine::start(cfg.clone()).await.unwrap();
        assert_eq!(engine1.local_port(), port);
        engine1.shutdown_and_wait().await;

        let engine2 = PeerboltEngine::start(cfg).await.unwrap();
        assert_eq!(
            engine2.local_port(),
            port,
            "Restarted engine must deterministically rebind the same port without shifting"
        );
        engine2.shutdown_and_wait().await;
    }

    #[test]
    fn test_identity_key_and_trust_bin_v0_to_v1_upgrade_migration() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        // 1. Seed legacy v0 raw 32-byte identity.key and headerless v0 trust.bin
        let legacy_id = IdentityKeyPair::generate().unwrap();
        let mut legacy_secret = [0u8; 32];
        legacy_secret.copy_from_slice(legacy_id.secret_key().as_slice());
        std::fs::write(data_dir.join("identity.key"), legacy_secret).unwrap();

        let mac_key = blake3::derive_key(
            "Peerbolt 2026-10-20 trust-store-mac",
            legacy_id.secret_key().as_slice(),
        );
        let peer_pub = [0x33u8; 32];
        let peer_id = pb_crypto::PeerId::from_public_key(&peer_pub);
        let record = pb_crypto::PeerRecord {
            peer_id,
            static_pub: peer_pub,
            first_seen: 1000,
            last_seen: 2000,
            last_display_name: "Migrated Laptop".into(),
            level: pb_crypto::TrustLevel::Trusted,
            auto_accept_policy: Some(pb_crypto::AutoAcceptPolicy::default()),
            pair_secret: None,
        };
        let cbor = pb_proto::encode_cbor(&vec![&record]).unwrap();
        let tag = blake3::keyed_hash(&mac_key, &cbor);
        let mut v0_trust = Vec::with_capacity(32 + cbor.len());
        v0_trust.extend_from_slice(tag.as_bytes());
        v0_trust.extend_from_slice(&cbor);
        std::fs::write(data_dir.join("trust.bin"), &v0_trust).unwrap();

        // 2. Boot persistent state -> loads cleanly AND upgrades both files to v1 on disk
        let (loaded_id, loaded_trust, loaded_mac) =
            PeerboltEngine::load_or_create_persistent_state(data_dir).unwrap();
        assert_eq!(loaded_id.peer_id(), legacy_id.peer_id());
        assert_eq!(loaded_mac, mac_key);
        assert_eq!(
            loaded_trust.get(&peer_id).unwrap().last_display_name,
            "Migrated Laptop"
        );

        let key_disk = std::fs::read(data_dir.join("identity.key")).unwrap();
        assert_eq!(key_disk.len(), IDENTITY_FILE_HEADER_LEN + 32);
        assert_eq!(&key_disk[..4], &IDENTITY_FILE_MAGIC);
        assert_eq!(u16::from_be_bytes([key_disk[4], key_disk[5]]), 1);
        assert_eq!(&key_disk[IDENTITY_FILE_HEADER_LEN..], &legacy_secret);

        let trust_disk = std::fs::read(data_dir.join("trust.bin")).unwrap();
        assert_eq!(
            TrustStore::detect_format_version(&trust_disk),
            pb_crypto::TRUST_STORE_VERSION
        );

        // 3. Reload v1 state cleanly
        let (reloaded_id, reloaded_trust, _) =
            PeerboltEngine::load_or_create_persistent_state(data_dir).unwrap();
        assert_eq!(reloaded_id.peer_id(), legacy_id.peer_id());
        assert_eq!(
            reloaded_trust.get(&peer_id).unwrap().level,
            pb_crypto::TrustLevel::Trusted
        );

        // 4. Future v2 trust.bin fails explicitly instead of silently wiping peers
        let mut v2_trust = vec![0u8; pb_crypto::TRUST_STORE_HEADER_LEN + 32];
        v2_trust[..4].copy_from_slice(&pb_crypto::TRUST_STORE_MAGIC);
        v2_trust[4..6].copy_from_slice(&2u16.to_be_bytes());
        std::fs::write(data_dir.join("trust.bin"), &v2_trust).unwrap();
        let trust_err = PeerboltEngine::load_or_create_persistent_state(data_dir)
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(trust_err, CoreError::Storage(_)));

        // 5. Future v2 identity.key fails explicitly instead of clobbering user identity
        let mut v2_key = [0u8; IDENTITY_FILE_HEADER_LEN + 32];
        v2_key[..4].copy_from_slice(&IDENTITY_FILE_MAGIC);
        v2_key[4..6].copy_from_slice(&2u16.to_be_bytes());
        std::fs::write(data_dir.join("identity.key"), v2_key).unwrap();
        let key_err = PeerboltEngine::load_or_create_persistent_state(data_dir)
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(key_err, CoreError::Storage(_)));
    }
}
