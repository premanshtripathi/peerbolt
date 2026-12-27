// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! High-level FFI API, hot-restart-safe engine singleton, and telemetry streams.
//!
//! Normative implementation of `docs/ARCHITECTURE.md`.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pb_core::engine::{EngineConfig, IncomingVisibility, PeerboltEngine};
use pb_core::events::EngineEvent;
use pb_crypto::identity::PeerId;
use pb_crypto::kdf::{current_discovery_epoch, trusted_discovery_token};
use pb_crypto::qr::{QrPairingPayload, WifiSecurity};
use pb_crypto::trust::{AutoAcceptPolicy, PeerRecord, TrustLevel};
use pb_net::discovery::{DiscoveryConfig, DiscoveryEngine, DiscoveryEvent, DiscoverySource};
use pb_net::race::CandidateAddr;
use pb_net::scoring::LinkClass;
use pb_proto::limits::SEGMENT_LEN;
use pb_proto::messages::CollisionPolicy;
use pb_storage::journal::{compute_file_key, Journal, JournalRecord, JournalRecordType};
use pb_storage::SourceInput;

use crate::types::{
    parse_peer_id, to_hex, FfiCollisionPolicy, FfiCoreError, FfiEngineConfig, FfiEngineEvent,
    FfiInterfaceInfo, FfiPartialTransfer, FfiPeerInfo, FfiProgressTick, FfiQrInfo, FfiTrustLevel,
    FfiTrustedPeer, FfiVisibilityMode,
};

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static ENGINE: Mutex<Option<Arc<FfiEngine>>> = Mutex::new(None);

/// Listener callback type for discrete engine events.
pub type FfiEventListener = Box<dyn Fn(FfiEngineEvent) + Send + Sync + 'static>;

/// Listener callback type for 10 Hz progress ticks.
pub type FfiProgressListener = Box<dyn Fn(FfiProgressTick) + Send + Sync + 'static>;

type EventListenerList = Arc<Mutex<Vec<FfiEventListener>>>;
type ProgressListenerList = Arc<Mutex<Vec<FfiProgressListener>>>;
type SessionPeersMap = Arc<Mutex<HashMap<u32, (PeerId, String)>>>;

/// Returns a reference to the global multi-thread Tokio runtime, initializing it once if needed.
pub fn get_runtime() -> Result<&'static tokio::runtime::Runtime, FfiCoreError> {
    if let Some(rt) = RUNTIME.get() {
        return Ok(rt);
    }
    let host_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let worker_threads = host_threads.clamp(2, 4);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let worker_threads = host_threads.clamp(4, 8);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("pb-worker")
        .worker_threads(worker_threads)
        .build()
        .map_err(|e| FfiCoreError {
            code: "RUNTIME_INIT_FAILED".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.runtime_init".into(),
            detail: Some(format!("Failed to initialize Tokio runtime: {e}")),
        })?;
    let _ = RUNTIME.set(rt);
    Ok(RUNTIME.get().expect("runtime initialized"))
}

/// Helper to execute an async future synchronously without panicking if called from within a Tokio context.
pub fn run_async<F, T>(rt: &tokio::runtime::Runtime, fut: F) -> T
where
    F: std::future::Future<Output = T>,
{
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        tokio::task::block_in_place(|| handle.block_on(fut))
    } else {
        rt.block_on(fut)
    }
}

struct DiscoveryStartParams {
    runtime: &'static tokio::runtime::Runtime,
    discovery_engine: Arc<tokio::sync::Mutex<Option<DiscoveryEngine>>>,
    last_discovery_ifaces: Arc<std::sync::Mutex<String>>,
    last_discovery_epoch: Arc<std::sync::Mutex<u64>>,
    visibility: Arc<Mutex<FfiVisibilityMode>>,
    core_engine: PeerboltEngine,
    device_name: String,
    device_class: String,
    cancel_tx: tokio::sync::watch::Sender<bool>,
    event_queue: Arc<Mutex<VecDeque<FfiEngineEvent>>>,
    event_listeners: EventListenerList,
}

/// Active Peerbolt engine instance exposed over FFI.
pub struct FfiEngine {
    core_engine: PeerboltEngine,
    config: FfiEngineConfig,
    runtime: &'static tokio::runtime::Runtime,
    discovery_engine: Arc<tokio::sync::Mutex<Option<DiscoveryEngine>>>,
    last_discovery_ifaces: Arc<std::sync::Mutex<String>>,
    last_discovery_epoch: Arc<std::sync::Mutex<u64>>,
    event_queue: Arc<Mutex<VecDeque<FfiEngineEvent>>>,
    latest_tick: Arc<RwLock<Option<FfiProgressTick>>>,
    event_listeners: EventListenerList,
    progress_listeners: ProgressListenerList,
    cancel_tx: tokio::sync::watch::Sender<bool>,
    visibility: Arc<Mutex<FfiVisibilityMode>>,
    visibility_gen: Arc<std::sync::atomic::AtomicU64>,
    session_peers: SessionPeersMap,
    data_dir: PathBuf,
    trust_mac_key: [u8; 32],
}

impl FfiEngine {
    /// Constructs and starts a new `FfiEngine` instance with the designated runtime and configuration.
    pub fn new(
        runtime: &'static tokio::runtime::Runtime,
        mut config: FfiEngineConfig,
    ) -> Result<Self, FfiCoreError> {
        if config.download_dir.trim().is_empty() || config.download_dir == "./Downloads" {
            let fallback_dl = std::env::var("HOME")
                .map(|h| PathBuf::from(h).join("Downloads").join("PeerBolt"))
                .unwrap_or_else(|_| std::env::temp_dir().join("PeerBoltReceived"));
            config.download_dir = fallback_dl.to_string_lossy().into_owned();
        }
        let data_dir = if config.temp_dir.trim().is_empty() || config.temp_dir == "./tmp" {
            std::env::var("HOME")
                .map(|h| {
                    PathBuf::from(h)
                        .join(".local")
                        .join("share")
                        .join("peerbolt")
                })
                .unwrap_or_else(|_| std::env::temp_dir().join("PeerBoltData"))
        } else {
            PathBuf::from(&config.temp_dir)
        };
        config.temp_dir = data_dir.to_string_lossy().into_owned();

        let identity_override = if let Some(ref hex_str) = config.identity_key_hex.take() {
            let trimmed = hex_str.trim();
            if trimmed.is_empty() {
                None
            } else {
                let raw = crate::types::from_hex(trimmed).map_err(|e| FfiCoreError {
                    code: "INVALID_IDENTITY_KEY".into(),
                    wire_code: None,
                    retryable: false,
                    message_key: "error.keywrap.invalid_hex".into(),
                    detail: Some(format!("Invalid identity_key_hex: {e}")),
                })?;
                if raw.len() != 32 {
                    return Err(FfiCoreError {
                        code: "INVALID_IDENTITY_KEY".into(),
                        wire_code: None,
                        retryable: false,
                        message_key: "error.keywrap.invalid_length".into(),
                        detail: Some(format!("Expected 32-byte identity key, got {}", raw.len())),
                    });
                }
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&raw);
                Some(arr)
            }
        } else {
            None
        };

        if config.require_wrapped_identity && identity_override.is_none() {
            return Err(FfiCoreError {
                code: "IDENTITY_KEYWRAP_REQUIRED".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.keywrap.required".into(),
                detail: Some(
                    "OS secure key storage is required; refusing plaintext identity.key fallback"
                        .into(),
                ),
            });
        }

        let (identity, trust_store, trust_mac_key) =
            PeerboltEngine::load_or_create_persistent_state_with_key(&data_dir, identity_override)
                .map_err(FfiCoreError::from)?;

        let engine_config = EngineConfig {
            display_name: config.device_name.clone(),
            bind_addr: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            listen_port: config.listen_port,
            default_dest_dir: PathBuf::from(&config.download_dir),
            default_collision_policy: config.default_collision_policy.into(),
            num_data_connections: 0,
            durability: pb_storage::sink::DurabilityMode::Safe,
        };

        let core_engine = run_async(
            runtime,
            PeerboltEngine::start_with_state(engine_config, identity, trust_store),
        )
        .map_err(FfiCoreError::from)?;
        core_engine.set_local_device_class(config.device_class.clone());
        core_engine.set_local_os_version(config.local_os_version.clone());
        core_engine.set_incoming_visibility(match config.visibility {
            FfiVisibilityMode::Everyone => IncomingVisibility::Everyone,
            FfiVisibilityMode::Contacts => IncomingVisibility::TrustedOnly,
            FfiVisibilityMode::Hidden => IncomingVisibility::Hidden,
        });
        core_engine.set_clipboard_pending_dir(data_dir.join("clipboard_pending"));
        core_engine.diagnostics().attach_log_file(
            data_dir.join("peerbolt.log"),
            pb_core::ROLLING_LOG_MAX_FILE_BYTES,
        );

        let (cancel_tx, _) = tokio::sync::watch::channel(false);
        let event_queue = Arc::new(Mutex::new(VecDeque::new()));
        let latest_tick: Arc<RwLock<Option<FfiProgressTick>>> = Arc::new(RwLock::new(None));
        let event_listeners: EventListenerList = Arc::new(Mutex::new(Vec::new()));
        let progress_listeners: ProgressListenerList = Arc::new(Mutex::new(Vec::new()));
        let visibility = Arc::new(Mutex::new(config.visibility));
        let session_peers: SessionPeersMap = Arc::new(Mutex::new(HashMap::new()));
        let discovery_engine = Arc::new(tokio::sync::Mutex::new(None));

        // 1. Subscribe to discrete core engine events
        let mut event_rx = core_engine.subscribe_events();
        let mut cancel_evt = cancel_tx.subscribe();
        let queue_clone = Arc::clone(&event_queue);
        let listeners_clone = Arc::clone(&event_listeners);
        let peers_clone = Arc::clone(&session_peers);
        let trust_clone = core_engine.trust_store();
        let data_dir_evt = data_dir.clone();
        let core_evt_engine = core_engine.clone();
        let tick_slot_evt = Arc::clone(&latest_tick);

        runtime.spawn(async move {
            loop {
                tokio::select! {
                    _ = cancel_evt.changed() => break,
                    evt_res = event_rx.recv() => {
                        match evt_res {
                            Ok(core_evt) => {
                                match &core_evt {
                                    EngineEvent::IncomingOffer { session, peer_id, peer_name, .. } => {
                                        peers_clone.lock().unwrap().insert(*session, (*peer_id, peer_name.clone()));
                                    }
                                    EngineEvent::SasReady { session, peer_id, peer_name, .. } => {
                                        peers_clone.lock().unwrap().insert(*session, (*peer_id, peer_name.clone()));
                                    }
                                    EngineEvent::SessionStateChanged {
                                        state: pb_core::SessionState::WaitingForAccept | pb_core::SessionState::Manifest,
                                        ..
                                    }
                                    | EngineEvent::PeerPaired { .. }
                                    | EngineEvent::SessionCompleted { .. } => {
                                        let store = trust_clone.lock().unwrap();
                                        PeerboltEngine::save_trust_store(&data_dir_evt, &trust_mac_key, &store);
                                    }
                                    _ => {}
                                }
                                // Keep latest_tick consistent with terminal/pairing lifecycle events
                                match &core_evt {
                                    EngineEvent::PeerPaired { session, .. } => {
                                        let mut slot = tick_slot_evt.write().unwrap();
                                        if slot.as_ref().is_some_and(|t| t.session == *session) {
                                            *slot = None;
                                        }
                                    }
                                    EngineEvent::SessionStateChanged {
                                        session,
                                        state:
                                            state @ (pb_core::SessionState::Completed
                                            | pb_core::SessionState::Cancelled
                                            | pb_core::SessionState::Failed),
                                        ..
                                    } => {
                                        let mut slot = tick_slot_evt.write().unwrap();
                                        if let Some(ref mut t) = *slot {
                                            if t.session == *session {
                                                if t.bytes_total == 0
                                                    && *state != pb_core::SessionState::Completed
                                                {
                                                    *slot = None;
                                                } else {
                                                    t.state = (*state).into();
                                                    t.speed_bps = 0;
                                                    t.eta_seconds = None;
                                                }
                                            }
                                        }
                                    }
                                    _ => {}
                                }

                                let mut ffi_evt = FfiEngineEvent::from(core_evt);
                                match &mut ffi_evt {
                                    FfiEngineEvent::SessionState {
                                        session,
                                        peer_device_class,
                                        peer_device_os,
                                        ..
                                    } => {
                                        *peer_device_class =
                                            core_evt_engine.session_peer_device_class(*session);
                                        *peer_device_os =
                                            core_evt_engine.session_peer_device_os(*session);
                                    }
                                    FfiEngineEvent::SessionCompleted {
                                        session,
                                        files_total,
                                        bytes_total,
                                        peer_device_class,
                                        peer_device_os,
                                        peer_os_version,
                                        peer_app_version,
                                        cipher_suite,
                                        crypto_resolver,
                                        zstd_used,
                                        wire_bytes,
                                        streams_peak,
                                        hash_retries,
                                        resumed_bytes,
                                        stage_attribution,
                                        tcp_stats,
                                        skipped_symlinks,
                                        ..
                                    } => {
                                        *peer_device_class =
                                            core_evt_engine.session_peer_device_class(*session);
                                        *peer_device_os =
                                            core_evt_engine.session_peer_device_os(*session);
                                        if let Some((ft, bt)) =
                                            core_evt_engine.session_totals(*session)
                                        {
                                            if ft > 0 {
                                                *files_total = Some(ft);
                                            }
                                            if bt > 0 {
                                                *bytes_total = Some(bt);
                                            }
                                        }
                                        if let Some(meta) =
                                            core_evt_engine.session_telemetry_meta(*session)
                                        {
                                            *peer_os_version = meta.peer_os_version;
                                            *peer_app_version = meta.peer_app_version;
                                            *cipher_suite = meta.cipher_suite;
                                            *crypto_resolver = meta.crypto_resolver;
                                            *zstd_used = meta.zstd_used;
                                            *wire_bytes = meta.wire_bytes;
                                            *streams_peak = meta.streams_peak;
                                            *hash_retries = meta.hash_retries;
                                            *resumed_bytes = meta.resumed_bytes;
                                            *stage_attribution = meta.stage_attribution.map(Box::new);
                                            *tcp_stats = meta.tcp_stats.map(Box::new);
                                            *skipped_symlinks = meta.skipped_symlinks;
                                        }
                                    }
                                    _ => {}
                                }
                                {
                                    let mut q = queue_clone.lock().unwrap();
                                    if q.len() >= 1000 {
                                        q.pop_front();
                                    }
                                    q.push_back(ffi_evt.clone());
                                }
                                let cbs = listeners_clone.lock().unwrap();
                                for cb in cbs.iter() {
                                    cb(ffi_evt.clone());
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            }
        });

        // 2. Subscribe to 10 Hz progress telemetry
        let mut progress_rx = core_engine.subscribe_progress();
        let mut cancel_prog = cancel_tx.subscribe();
        let tick_slot = Arc::clone(&latest_tick);
        let prog_listeners = Arc::clone(&progress_listeners);

        runtime.spawn(async move {
            loop {
                tokio::select! {
                    _ = cancel_prog.changed() => break,
                    changed_res = progress_rx.changed() => {
                        if changed_res.is_err() {
                            break;
                        }
                        let tick_opt = progress_rx.borrow().clone();
                        if let Some(tick) = tick_opt {
                            let ffi_tick = FfiProgressTick::from(tick);
                            {
                                let mut slot = tick_slot.write().unwrap();
                                *slot = Some(ffi_tick.clone());
                            }
                            let cbs = prog_listeners.lock().unwrap();
                            for cb in cbs.iter() {
                                cb(ffi_tick.clone());
                            }
                        } else {
                            *tick_slot.write().unwrap() = None;
                        }
                    }
                }
            }
        });

        Ok(Self {
            core_engine,
            config,
            runtime,
            discovery_engine,
            last_discovery_ifaces: Arc::new(std::sync::Mutex::new(String::new())),
            last_discovery_epoch: Arc::new(std::sync::Mutex::new(0)),
            event_queue,
            latest_tick,
            event_listeners,
            progress_listeners,
            cancel_tx,
            visibility,
            visibility_gen: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            session_peers,
            data_dir,
            trust_mac_key,
        })
    }

    /// Returns the local TCP listener port.
    pub fn local_port(&self) -> u16 {
        self.core_engine.local_port()
    }

    /// Returns the local Peer ID formatted as a Base32 string.
    pub fn peer_id(&self) -> String {
        self.core_engine.peer_id().to_string()
    }

    fn discovery_start_params(&self) -> DiscoveryStartParams {
        DiscoveryStartParams {
            runtime: self.runtime,
            discovery_engine: Arc::clone(&self.discovery_engine),
            last_discovery_ifaces: Arc::clone(&self.last_discovery_ifaces),
            last_discovery_epoch: Arc::clone(&self.last_discovery_epoch),
            visibility: Arc::clone(&self.visibility),
            core_engine: self.core_engine.clone(),
            device_name: self.config.device_name.clone(),
            device_class: self.config.device_class.clone(),
            cancel_tx: self.cancel_tx.clone(),
            event_queue: Arc::clone(&self.event_queue),
            event_listeners: Arc::clone(&self.event_listeners),
        }
    }

    /// Updates visibility mode and optional expiration timer.
    pub fn set_visibility(
        &self,
        mode: FfiVisibilityMode,
        duration_secs: Option<u64>,
    ) -> Result<(), FfiCoreError> {
        let my_gen = self
            .visibility_gen
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        {
            let mut vis = self.visibility.lock().unwrap();
            *vis = mode;
        }
        self.core_engine.set_incoming_visibility(match mode {
            FfiVisibilityMode::Everyone => IncomingVisibility::Everyone,
            FfiVisibilityMode::Contacts => IncomingVisibility::TrustedOnly,
            FfiVisibilityMode::Hidden => IncomingVisibility::Hidden,
        });

        // Restart DiscoveryEngine asynchronously off the UI thread so visibility toggles
        // never stall Flutter (especially during Windows WinSock/mDNS teardown).
        let restart_params = self.discovery_start_params();
        let restart_gen = Arc::clone(&self.visibility_gen);
        self.runtime.spawn(async move {
            let _ =
                Self::start_discovery_with_mode(restart_params, Some((restart_gen, my_gen))).await;
        });

        if let Some(secs) = duration_secs {
            let params = self.discovery_start_params();
            let gen_arc = Arc::clone(&self.visibility_gen);
            let mut cancel_timer = self.cancel_tx.subscribe();
            self.runtime.spawn(async move {
                tokio::select! {
                    _ = cancel_timer.changed() => {}
                    _ = tokio::time::sleep(Duration::from_secs(secs)) => {
                        if gen_arc.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
                            return;
                        }
                        *params.visibility.lock().unwrap() = FfiVisibilityMode::Contacts;
                        params.core_engine.set_incoming_visibility(IncomingVisibility::TrustedOnly);
                        let _ = Self::start_discovery_with_mode(params, Some((gen_arc, my_gen)))
                            .await;
                    }
                }
            });
        }
        Ok(())
    }

    /// Starts local mDNS and UDP broadcast discovery asynchronously off the UI thread.
    pub fn start_discovery(&self) -> Result<(), FfiCoreError> {
        let vis_gen = self
            .visibility_gen
            .load(std::sync::atomic::Ordering::SeqCst);
        let gen_arc = Arc::clone(&self.visibility_gen);
        let params = self.discovery_start_params();
        self.runtime.spawn(async move {
            if gen_arc.load(std::sync::atomic::Ordering::SeqCst) != vis_gen {
                return;
            }
            let _ = Self::start_discovery_inner(params).await;
        });
        Ok(())
    }

    async fn start_discovery_inner(params: DiscoveryStartParams) -> Result<(), FfiCoreError> {
        Self::start_discovery_with_mode(params, None).await
    }

    async fn start_discovery_with_mode(
        params: DiscoveryStartParams,
        restart_if_running: Option<(Arc<std::sync::atomic::AtomicU64>, u64)>,
    ) -> Result<(), FfiCoreError> {
        let mut disc_guard = params.discovery_engine.lock().await;
        if *params.cancel_tx.borrow() {
            return Ok(());
        }
        if let Some((ref gen_arc, expected_gen)) = restart_if_running {
            if disc_guard.is_none()
                || gen_arc.load(std::sync::atomic::Ordering::SeqCst) != expected_gen
            {
                return Ok(());
            }
        }

        let mut iface_addrs: Vec<String> = tokio::task::spawn_blocking(|| {
            pb_net::interfaces::scan_interfaces(
                &pb_net::interfaces::InterfaceFilterPolicy::default(),
            )
            .into_iter()
            .flat_map(|i| i.ipv4.into_iter().map(|v| v.addr.to_string()))
            .collect()
        })
        .await
        .unwrap_or_default();
        iface_addrs.sort();
        iface_addrs.dedup();
        let iface_sig = iface_addrs.join(",");

        let epoch = current_discovery_epoch();
        if disc_guard.is_some() {
            let prev_sig = params.last_discovery_ifaces.lock().unwrap().clone();
            let prev_epoch = *params.last_discovery_epoch.lock().unwrap();
            if restart_if_running.is_none() && prev_sig == iface_sig && prev_epoch == epoch {
                return Ok(());
            }
            if let Some(mut old_disc) = disc_guard.take() {
                let _ = tokio::task::spawn_blocking(move || old_disc.shutdown()).await;
            }
        }
        if *params.cancel_tx.borrow() {
            return Ok(());
        }
        *params.last_discovery_ifaces.lock().unwrap() = iface_sig;
        *params.last_discovery_epoch.lock().unwrap() = epoch;

        let vis = *params.visibility.lock().unwrap();
        let token = if vis == FfiVisibilityMode::Hidden {
            rand::random()
        } else {
            trusted_discovery_token(&params.core_engine.static_public_key(), epoch)
        };
        let disc_config = DiscoveryConfig {
            display_name: params.device_name.clone(),
            device_class: params.device_class.clone(),
            tcp_port: params.core_engine.local_port(),
            token,
            epoch,
            cipher_caps: pb_crypto::local_cipher_caps(),
            feature_bits: pb_proto::FEATURE_ZSTD,
            is_busy: false,
            contacts_only: vis == FfiVisibilityMode::Contacts,
            advertise: vis != FfiVisibilityMode::Hidden,
            enable_mdns: true,
            enable_udp_beacon: true,
            enable_sweep_fallback: true,
            sweep_timeout: Duration::from_secs(8),
        };

        let disc = DiscoveryEngine::start(disc_config)
            .await
            .map_err(FfiCoreError::from)?;
        let mut rx = disc.subscribe_events();
        let mut cancel_engine = params.cancel_tx.subscribe();
        let mut cancel_disc = disc.cancel_receiver();
        let peer_table = disc.peer_table();
        let queue = Arc::clone(&params.event_queue);
        let listeners = Arc::clone(&params.event_listeners);
        let trust_store_disc = params.core_engine.trust_store();

        params.runtime.spawn(async move {
            // Two-speed expiry (#15b):
            // 1) Graceful close / Visibility Off -> instant (<300 ms) via mDNS ServiceRemoved.
            // 2) Hard crash / out-of-range -> 10 s for UDP-beaconing peers (2 s interval,
            //    absorbs dropped Wi-Fi beacons + jitter) or 30 s fallback for mDNS-only peers.
            // Safety-net fallback ceilings; active 5 s TCP liveness probing in `pb-net`
            // handles fast eviction (5 s on TCP RST / 7-8 s on timeout) and emits
            // `PeerUpserted` when alive so live peers never flap.
            const UDP_STALE_TIMEOUT: Duration = Duration::from_secs(14);
            const MDNS_ONLY_STALE_TIMEOUT: Duration = Duration::from_secs(16);

            struct SeenPeerState {
                token: [u8; 16],
                last_seen: std::time::Instant,
                saw_udp_beacon: bool,
                mdns_removed_at: Option<std::time::Instant>,
            }

            let dispatch = |evt: FfiEngineEvent| {
                {
                    let mut q = queue.lock().unwrap();
                    if q.len() >= 1000 {
                        q.pop_front();
                    }
                    q.push_back(evt.clone());
                }
                let cbs = listeners.lock().unwrap();
                for cb in cbs.iter() {
                    cb(evt.clone());
                }
            };

            let mut seen_peers: HashMap<String, SeenPeerState> = HashMap::new();
            let mut prune_tick = tokio::time::interval(Duration::from_secs(1));
            loop {
                tokio::select! {
                    _ = cancel_engine.changed() => break,
                    _ = cancel_disc.changed() => break,
                    _ = prune_tick.tick() => {
                        let now = std::time::Instant::now();
                        let stale: Vec<(String, [u8; 16])> = seen_peers
                            .iter()
                            .filter(|(_, st)| {
                                if let Some(removed_at) = st.mdns_removed_at {
                                    if st.last_seen <= removed_at
                                        && now.duration_since(removed_at)
                                            >= Duration::from_millis(2500)
                                    {
                                        return true;
                                    }
                                }
                                let limit = if st.saw_udp_beacon {
                                    UDP_STALE_TIMEOUT
                                } else {
                                    MDNS_ONLY_STALE_TIMEOUT
                                };
                                now.duration_since(st.last_seen) > limit
                            })
                            .map(|(k, st)| (k.clone(), st.token))
                            .collect();
                        if !stale.is_empty() {
                            let mut table = peer_table.write().await;
                            for (id, tok) in stale {
                                seen_peers.remove(&id);
                                table.remove(&tok);
                                dispatch(FfiEngineEvent::PeerLost { peer_id_hex: id });
                            }
                        }
                    }
                    ev_res = rx.recv() => {
                        match ev_res {
                            Ok(DiscoveryEvent::PeerUpserted(peer)) => {
                                let token = peer.token;
                                let is_udp = peer.source == DiscoverySource::T2UdpBeacon;
                                let contacts_only = peer.contacts_only;
                                let peer_epoch = peer.epoch;
                                let mut ffi_peer = FfiPeerInfo::from(peer);

                                let now_epoch = current_discovery_epoch();
                                let matched = {
                                    let store = trust_store_disc.lock().unwrap();
                                    store
                                        .find_by_trusted_token(now_epoch, &token)
                                        .or_else(|| {
                                            if peer_epoch > 1 && peer_epoch != now_epoch {
                                                store.find_by_trusted_token(peer_epoch, &token)
                                            } else {
                                                None
                                            }
                                        })
                                        .map(|rec| {
                                            (
                                                to_hex(rec.peer_id.as_bytes()),
                                                rec.last_display_name.clone(),
                                            )
                                        })
                                };
                                if let Some((trusted_id_hex, trusted_name)) = matched {
                                    ffi_peer.is_trusted = true;
                                    ffi_peer.trusted_peer_id_hex = Some(trusted_id_hex);
                                    if (contacts_only
                                        || ffi_peer.display_name.trim().is_empty()
                                        || ffi_peer.display_name == "Unknown Peer")
                                        && !trusted_name.is_empty()
                                    {
                                        ffi_peer.display_name = trusted_name;
                                    }
                                } else if contacts_only {
                                    // Hide untrusted contacts-only peers completely
                                    continue;
                                }

                                let id = ffi_peer.peer_id_hex.clone();
                                let is_new = match seen_peers.get_mut(&id) {
                                    Some(st) => {
                                        st.last_seen = std::time::Instant::now();
                                        st.saw_udp_beacon |= is_udp;
                                        st.mdns_removed_at = None;
                                        false
                                    }
                                    None => {
                                        seen_peers.insert(
                                            id,
                                            SeenPeerState {
                                                token,
                                                last_seen: std::time::Instant::now(),
                                                saw_udp_beacon: is_udp,
                                                mdns_removed_at: None,
                                            },
                                        );
                                        true
                                    }
                                };
                                let evt = if is_new {
                                    FfiEngineEvent::PeerFound(ffi_peer)
                                } else {
                                    FfiEngineEvent::PeerUpdated(ffi_peer)
                                };
                                dispatch(evt);
                            }
                            Ok(DiscoveryEvent::PeerRemoved { token }) => {
                                let id = to_hex(&token);
                                let now = std::time::Instant::now();
                                let defer = seen_peers
                                    .get(&id)
                                    .map(|st| {
                                        st.saw_udp_beacon
                                            && now.duration_since(st.last_seen)
                                                < Duration::from_secs(4)
                                    })
                                    .unwrap_or(false);
                                if defer {
                                    if let Some(st) = seen_peers.get_mut(&id) {
                                        st.mdns_removed_at.get_or_insert(now);
                                    }
                                } else if seen_peers.remove(&id).is_some() {
                                    dispatch(FfiEngineEvent::PeerLost { peer_id_hex: id });
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            }
        });

        *disc_guard = Some(disc);
        Ok(())
    }

    /// Stops local discovery services asynchronously off the UI thread.
    pub fn stop_discovery(&self) -> Result<(), FfiCoreError> {
        self.visibility_gen
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        *self.last_discovery_ifaces.lock().unwrap() = String::new();
        *self.last_discovery_epoch.lock().unwrap() = 0;
        let last_epoch = Arc::clone(&self.last_discovery_epoch);
        let disc_engine = Arc::clone(&self.discovery_engine);
        self.runtime.spawn(async move {
            let mut disc_guard = disc_engine.lock().await;
            if *last_epoch.lock().unwrap() != 0 {
                return;
            }
            if let Some(mut disc) = disc_guard.take() {
                disc.shutdown();
            }
        });
        Ok(())
    }

    /// Initiates file transfer session targeting candidate addresses or a QR URI.
    pub fn send_to_peer(
        &self,
        target_addrs: Vec<String>,
        source_paths: Vec<String>,
        qr_uri: Option<String>,
    ) -> Result<u32, FfiCoreError> {
        let inputs: Vec<SourceInput> = source_paths
            .into_iter()
            .map(|p| SourceInput::Path(PathBuf::from(p)))
            .collect();
        self.send_inputs_to_peer(target_addrs, inputs, qr_uri)
    }

    /// Initiates a zero-copy transfer session from mixed paths, owned Unix FDs, and memory blobs.
    pub fn send_inputs_to_peer(
        &self,
        target_addrs: Vec<String>,
        source_inputs: Vec<SourceInput>,
        qr_uri: Option<String>,
    ) -> Result<u32, FfiCoreError> {
        self.send_inputs_to_peer_with_options(target_addrs, source_inputs, qr_uri, false)
    }

    /// Initiates a zero-copy transfer session with explicit clipboard tagging.
    pub fn send_inputs_to_peer_with_options(
        &self,
        target_addrs: Vec<String>,
        source_inputs: Vec<SourceInput>,
        qr_uri: Option<String>,
        is_clipboard: bool,
    ) -> Result<u32, FfiCoreError> {
        let mut candidates = Vec::new();
        for addr_str in target_addrs {
            if let Ok(remote_addr) = addr_str.parse::<SocketAddr>() {
                if let IpAddr::V6(v6) = remote_addr.ip() {
                    if (v6.segments()[0] & 0xffc0) == 0xfe80 {
                        continue;
                    }
                }
                candidates.push(CandidateAddr {
                    local_if_index: None,
                    local_if_name: None,
                    local_addr: None,
                    remote_addr,
                    link_class: LinkClass::Wifi5or6GHz,
                    est_bps: 100_000_000,
                });
            }
        }
        if candidates.is_empty() && qr_uri.is_none() {
            return Err(FfiCoreError {
                code: "INVALID_TARGET_ADDR".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.addr.invalid".into(),
                detail: Some("No valid target socket addresses provided".into()),
            });
        }

        if source_inputs.is_empty() {
            return Err(FfiCoreError {
                code: "EMPTY_SOURCE_INPUTS".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.source.empty".into(),
                detail: Some("No files, file descriptors, or memory payloads provided".into()),
            });
        }

        let qr_payload = match qr_uri {
            Some(uri) => Some(QrPairingPayload::parse_uri(&uri).map_err(|e| FfiCoreError {
                code: "INVALID_QR_URI".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.qr.invalid".into(),
                detail: Some(e.to_string()),
            })?),
            None => None,
        };

        let session_handle = run_async(
            self.runtime,
            self.core_engine.send_inputs_with_options(
                candidates,
                source_inputs,
                qr_payload,
                None,
                is_clipboard,
            ),
        )
        .map_err(FfiCoreError::from)?;

        Ok(session_handle)
    }

    /// Accepts an incoming file transfer offer.
    pub fn accept_offer(
        &self,
        session: u32,
        dest_dir: Option<String>,
        collision_policy: FfiCollisionPolicy,
    ) -> Result<(), FfiCoreError> {
        self.core_engine
            .respond_to_offer(
                session,
                true,
                dest_dir.map(PathBuf::from),
                collision_policy.into(),
            )
            .map_err(FfiCoreError::from)
    }

    /// Declines an incoming file transfer offer, with optional blocking.
    pub fn decline_offer(&self, session: u32, block_peer: bool) -> Result<(), FfiCoreError> {
        if block_peer {
            let peer_info = self.session_peers.lock().unwrap().get(&session).cloned();
            if let Some((pid, _name)) = peer_info {
                let trust_store_arc = self.core_engine.trust_store();
                let mut store = trust_store_arc.lock().unwrap();
                if let Some(record) = store.get_mut(&pid) {
                    record.level = TrustLevel::Blocked;
                } else {
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_secs();
                    store.insert(PeerRecord {
                        peer_id: pid,
                        static_pub: [0u8; 32],
                        first_seen: now,
                        last_seen: now,
                        last_display_name: "Blocked Peer".into(),
                        level: TrustLevel::Blocked,
                        auto_accept_policy: None,
                        pair_secret: None,
                    });
                }
            }
        }
        self.core_engine
            .respond_to_offer(session, false, None, CollisionPolicy::AutoRename)
            .map_err(FfiCoreError::from)
    }

    /// Submits SAS confirmation for the designated session.
    pub fn confirm_sas(&self, session: u32, matches: bool) -> Result<(), FfiCoreError> {
        let res = self
            .core_engine
            .confirm_sas(session, matches)
            .map_err(FfiCoreError::from);
        if res.is_ok() && matches {
            let ts = self.core_engine.trust_store();
            let data_dir = self.data_dir.clone();
            let mac_key = self.trust_mac_key;
            self.runtime.spawn(async move {
                tokio::time::sleep(Duration::from_millis(300)).await;
                let store = ts.lock().unwrap();
                PeerboltEngine::save_trust_store(&data_dir, &mac_key, &store);
            });
        }
        res
    }

    /// Cancels an active transfer session.
    pub fn cancel_session(&self, session: u32, delete_partial: bool) -> Result<(), FfiCoreError> {
        self.core_engine
            .cancel_session(session, delete_partial)
            .map_err(FfiCoreError::from)
    }

    /// Generates a single-use QR pairing payload URI string.
    pub fn generate_qr_uri(
        &self,
        ssid: String,
        psk: String,
        sec: String,
        ip: String,
        ttl_secs: u64,
    ) -> Result<String, FfiCoreError> {
        let security: WifiSecurity = sec.parse().map_err(|e| FfiCoreError {
            code: "INVALID_WIFI_SECURITY".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.qr.security".into(),
            detail: Some(format!("{e}")),
        })?;
        let ip_addr: IpAddr = ip.parse().map_err(|e| FfiCoreError {
            code: "INVALID_IP_ADDR".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.ip.invalid".into(),
            detail: Some(format!("Invalid IP address '{ip}': {e}")),
        })?;
        let payload = self
            .core_engine
            .generate_pairing_qr(&ssid, &psk, security, ip_addr, ttl_secs);
        Ok(payload.to_uri())
    }

    /// Returns all trusted peer records.
    pub fn list_trusted_peers(&self) -> Result<Vec<FfiTrustedPeer>, FfiCoreError> {
        let store = self.core_engine.trust_store();
        let store_guard = store.lock().unwrap();
        let peers = store_guard.all_records();
        let mut out = Vec::with_capacity(peers.len());
        for p in peers {
            let pol = if p.level == TrustLevel::Trusted {
                p.auto_accept_policy
                    .unwrap_or_else(AutoAcceptPolicy::default)
            } else {
                AutoAcceptPolicy::manual_default()
            };
            out.push(FfiTrustedPeer {
                peer_id_hex: to_hex(p.peer_id.as_bytes()),
                display_name: p.last_display_name,
                trust_level: p.level.into(),
                last_seen_epoch_ms: p.last_seen.saturating_mul(1000),
                auto_accept_files: pol.auto_accept_files,
                auto_accept_clipboard: pol.auto_accept_clipboard,
                auto_copy_clipboard: pol.auto_copy_clipboard,
                max_session_bytes: pol.max_session_bytes,
            });
        }
        Ok(out)
    }

    /// Sets or updates trust classification for a peer and persists `trust.bin` immediately.
    pub fn set_peer_trust(
        &self,
        peer_id: String,
        level: FfiTrustLevel,
    ) -> Result<(), FfiCoreError> {
        let pid = parse_peer_id(&peer_id)?;
        let trust_level: pb_crypto::TrustLevel = level.into();
        let store_arc = self.core_engine.trust_store();
        let mut store_guard = store_arc.lock().unwrap();
        if let Some(record) = store_guard.get_mut(&pid) {
            record.level = trust_level;
            if trust_level == pb_crypto::TrustLevel::Trusted {
                record
                    .auto_accept_policy
                    .get_or_insert_with(pb_crypto::AutoAcceptPolicy::default);
            } else {
                record.auto_accept_policy = None;
            }
        } else {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            store_guard.insert(PeerRecord {
                peer_id: pid,
                static_pub: [0u8; 32],
                first_seen: now,
                last_seen: now,
                last_display_name: "Configured Peer".into(),
                level: trust_level,
                auto_accept_policy: if trust_level == pb_crypto::TrustLevel::Trusted {
                    Some(pb_crypto::AutoAcceptPolicy::default())
                } else {
                    None
                },
                pair_secret: None,
            });
        }
        PeerboltEngine::save_trust_store(&self.data_dir, &self.trust_mac_key, &store_guard);
        Ok(())
    }

    /// Updates granular per-device auto-accept & clipboard policy and persists `trust.bin`.
    pub fn set_peer_policy(
        &self,
        peer_id: String,
        auto_accept_files: bool,
        auto_accept_clipboard: bool,
        auto_copy_clipboard: bool,
        max_session_bytes: Option<u64>,
    ) -> Result<(), FfiCoreError> {
        let pid = parse_peer_id(&peer_id)?;
        let store_arc = self.core_engine.trust_store();
        let mut store_guard = store_arc.lock().unwrap();
        let Some(record) = store_guard.get_mut(&pid) else {
            return Err(FfiCoreError {
                code: "PEER_NOT_FOUND".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.trust.peer_not_found".into(),
                detail: Some(format!("No trust record found for peer '{peer_id}'")),
            });
        };
        let mut policy = record
            .auto_accept_policy
            .clone()
            .unwrap_or_else(AutoAcceptPolicy::default);
        policy.auto_accept_files = auto_accept_files;
        policy.auto_accept_clipboard = auto_accept_clipboard;
        policy.auto_copy_clipboard = auto_copy_clipboard;
        if let Some(cap) = max_session_bytes {
            policy.max_session_bytes = cap;
        }
        record.auto_accept_policy = Some(policy);
        PeerboltEngine::save_trust_store(&self.data_dir, &self.trust_mac_key, &store_guard);
        Ok(())
    }

    /// Returns the private staging directory for ephemeral clipboard transfers.
    pub fn clipboard_pending_dir(&self) -> String {
        self.core_engine
            .clipboard_pending_dir()
            .to_string_lossy()
            .into_owned()
    }

    /// Sweeps expired files in `clipboard_pending/` older than `max_age_secs`.
    pub fn sweep_clipboard_pending(&self, max_age_secs: u64) -> usize {
        let dir = self.core_engine.clipboard_pending_dir();
        PeerboltEngine::sweep_expired_clipboard_pending(&dir, Duration::from_secs(max_age_secs))
    }

    /// Probes candidate `ip:port` addresses for reachability, RTT, and identity without sending files.
    pub fn probe_peer(
        &self,
        target_addrs: Vec<String>,
        timeout_ms: u64,
    ) -> Result<crate::types::FfiPeerProbeResult, FfiCoreError> {
        let candidates: Vec<pb_net::race::CandidateAddr> = target_addrs
            .into_iter()
            .filter_map(|s| s.parse::<std::net::SocketAddr>().ok())
            .map(|remote_addr| pb_net::race::CandidateAddr {
                local_if_index: None,
                local_if_name: None,
                local_addr: None,
                remote_addr,
                link_class: pb_net::LinkClass::Wifi5or6GHz,
                est_bps: 100_000_000,
            })
            .collect();
        let timeout = Duration::from_millis(timeout_ms.clamp(500, 10_000));
        let res = self
            .runtime
            .block_on(self.core_engine.probe_peer(candidates, timeout))
            .map_err(FfiCoreError::from)?;
        Ok(crate::types::FfiPeerProbeResult {
            resolved_addr: res.resolved_addr.to_string(),
            rtt_ms: res.rtt_ms,
            peer_id_hex: to_hex(res.peer_id.as_bytes()),
            display_name: res.display_name,
            device_class: res.device_class,
            device_os: res.device_os,
            os_version: res.os_version,
            app_version: res.app_version,
            trust_level: res.trust_level.into(),
            visibility_restricted: res.visibility_restricted,
        })
    }

    /// Runs an authenticated, memory-only link speed test against candidate `ip:port` addresses (#41c / B10).
    pub fn test_link_speed(
        &self,
        target_addrs: Vec<String>,
        duration_ms: u64,
    ) -> Result<crate::types::FfiLinkSpeedTestResult, FfiCoreError> {
        let candidates: Vec<pb_net::race::CandidateAddr> = target_addrs
            .into_iter()
            .filter_map(|s| s.parse::<std::net::SocketAddr>().ok())
            .map(|remote_addr| pb_net::race::CandidateAddr {
                local_if_index: None,
                local_if_name: None,
                local_addr: None,
                remote_addr,
                link_class: pb_net::LinkClass::Wifi5or6GHz,
                est_bps: 100_000_000,
            })
            .collect();
        let duration = Duration::from_millis(duration_ms.clamp(1000, 10_000));
        let res = self
            .runtime
            .block_on(self.core_engine.test_link_speed(candidates, duration))
            .map_err(FfiCoreError::from)?;
        Ok(crate::types::FfiLinkSpeedTestResult {
            resolved_addr: res.resolved_addr.to_string(),
            peer_name: res.peer_name,
            cipher_suite: res.cipher_suite,
            rtt_ms: res.rtt_ms,
            bytes_transferred: res.bytes_transferred,
            duration_ms: res.duration_ms,
            throughput_bps: res.throughput_bps,
            kernel_rtt_us: res.kernel_rtt_us,
            tcp_retransmits: res.tcp_retransmits,
            snd_cwnd: res.snd_cwnd,
            delivery_rate_bps: res.delivery_rate_bps,
        })
    }

    /// Initiates a zero-file mutual SAS pairing session that promotes both peers to Trusted.
    pub fn pair_peer(
        &self,
        target_addrs: Vec<String>,
        qr_uri: Option<String>,
    ) -> Result<u32, FfiCoreError> {
        let candidates: Vec<pb_net::race::CandidateAddr> = target_addrs
            .into_iter()
            .filter_map(|s| s.parse::<std::net::SocketAddr>().ok())
            .map(|remote_addr| pb_net::race::CandidateAddr {
                local_if_index: None,
                local_if_name: None,
                local_addr: None,
                remote_addr,
                link_class: pb_net::LinkClass::Wifi5or6GHz,
                est_bps: 100_000_000,
            })
            .collect();
        let qr_payload = match qr_uri {
            Some(uri) if !uri.trim().is_empty() => Some(
                pb_crypto::qr::QrPairingPayload::parse_uri(&uri)
                    .map_err(|e| FfiCoreError::from(pb_core::CoreError::from(e)))?,
            ),
            _ => None,
        };
        self.runtime
            .block_on(self.core_engine.pair_peer(candidates, qr_payload))
            .map_err(FfiCoreError::from)
    }

    /// Removes a peer from the trust store and persists `trust.bin` immediately.
    pub fn forget_peer(&self, peer_id: String) -> Result<bool, FfiCoreError> {
        let pid = parse_peer_id(&peer_id)?;
        let store = self.core_engine.trust_store();
        let mut store_guard = store.lock().unwrap();
        let removed = store_guard.remove(&pid).is_some();
        if removed {
            PeerboltEngine::save_trust_store(&self.data_dir, &self.trust_mac_key, &store_guard);
        }
        Ok(removed)
    }

    /// Lists incomplete partial transfers and resume journals in `dest_dir`.
    pub fn list_partial_transfers(
        &self,
        dest_dir: String,
    ) -> Result<Vec<FfiPartialTransfer>, FfiCoreError> {
        let dest_path = Path::new(&dest_dir);
        if pb_storage::is_scoped_storage_root(dest_path) {
            let Some(backend) = pb_storage::active_scoped_storage_backend() else {
                return Ok(Vec::new());
            };
            let entries = backend.list_partials(&dest_dir).map_err(|e| FfiCoreError {
                code: "STORAGE_ERR".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.storage".into(),
                detail: Some(e.to_string()),
            })?;
            let journal_path =
                pb_core::engine::resolve_journal_path(dest_path, &self.data_dir.join("journals"));
            #[cfg_attr(not(unix), allow(unused_variables))]
            let journal_state = if journal_path.exists() {
                Journal::replay(&journal_path).ok()
            } else {
                None
            };
            let mut out: Vec<FfiPartialTransfer> = entries
                .into_iter()
                .map(|e| {
                    let orig_name = e
                        .file_name
                        .strip_suffix(".pbpart")
                        .or_else(|| e.file_name.strip_suffix(".part"))
                        .unwrap_or(&e.file_name)
                        .to_string();
                    let bytes_total = e.bytes_on_disk;
                    let total_segments = if bytes_total == 0 {
                        0
                    } else {
                        bytes_total.div_ceil(SEGMENT_LEN) as u32
                    };
                    #[cfg_attr(not(unix), allow(unused_mut))]
                    let mut completed_segments = 0;
                    let mut file_key_hex = String::new();

                    #[cfg(unix)]
                    if let Some(ref jstate) = journal_state {
                        if let Ok(Some(fd)) = backend.open_existing_part_fd(&dest_dir, &e.file_name)
                        {
                            if fd >= 0 {
                                use std::os::unix::io::FromRawFd;
                                // SAFETY: `open_existing_part_fd` transfers exclusive ownership of `fd`.
                                let part_file = unsafe { std::fs::File::from_raw_fd(fd) };
                                if let Some((k, count)) =
                                    jstate.match_part_file(&part_file, bytes_total)
                                {
                                    completed_segments = count.min(total_segments);
                                    file_key_hex = to_hex(&k);
                                }
                            }
                        }
                    }

                    if file_key_hex.is_empty() {
                        let key = compute_file_key(&[0u8; 16], &orig_name, bytes_total, 0);
                        file_key_hex = to_hex(&key);
                    }

                    FfiPartialTransfer {
                        file_key_hex,
                        file_name: orig_name,
                        part_path: e.file_name,
                        completed_segments,
                        total_segments,
                        bytes_total,
                    }
                })
                .collect();
            out.sort_by(|a, b| a.file_name.cmp(&b.file_name));
            return Ok(out);
        }
        if !dest_path.exists() || !dest_path.is_dir() {
            return Ok(Vec::new());
        }

        let journal_path = dest_path.join(".peerbolt.journal");
        let journal_state = if journal_path.exists() {
            Journal::replay(&journal_path).ok()
        } else {
            None
        };

        fn collect_partials_recursive(
            root: &Path,
            dir: &Path,
            journal_state: Option<&pb_storage::journal::JournalState>,
            out: &mut Vec<FfiPartialTransfer>,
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
                    collect_partials_recursive(root, &path, journal_state, out, depth + 1);
                } else if ft.is_file() {
                    if let Some(file_name) = path.file_name().and_then(|n| n.to_str()) {
                        if file_name.ends_with(".pbpart") && file_name != ".peerbolt.journal" {
                            let rel_display = path
                                .strip_prefix(root)
                                .unwrap_or(&path)
                                .to_string_lossy()
                                .replace('\\', "/");
                            let orig_name = rel_display
                                .strip_suffix(".pbpart")
                                .unwrap_or(&rel_display)
                                .to_string();
                            let meta = entry.metadata().ok();
                            let bytes_total = meta.map(|m| m.len()).unwrap_or(0);
                            let total_segments = if bytes_total == 0 {
                                0
                            } else {
                                bytes_total.div_ceil(SEGMENT_LEN) as u32
                            };

                            let mut completed_segments = 0;
                            let mut file_key_hex = String::new();

                            if let Some(jstate) = journal_state {
                                if let Ok(part_file) = std::fs::File::open(&path) {
                                    if let Some((k, count)) =
                                        jstate.match_part_file(&part_file, bytes_total)
                                    {
                                        completed_segments = count.min(total_segments);
                                        file_key_hex = to_hex(&k);
                                    }
                                }
                            }

                            if file_key_hex.is_empty() {
                                let key = compute_file_key(&[0u8; 16], &orig_name, bytes_total, 0);
                                file_key_hex = to_hex(&key);
                            }

                            out.push(FfiPartialTransfer {
                                file_key_hex,
                                file_name: orig_name,
                                part_path: path.to_string_lossy().to_string(),
                                completed_segments,
                                total_segments,
                                bytes_total,
                            });
                        }
                    }
                }
            }
        }

        let mut partials = Vec::new();
        collect_partials_recursive(
            dest_path,
            dest_path,
            journal_state.as_ref(),
            &mut partials,
            0,
        );
        partials.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        Ok(partials)
    }

    /// Deletes a partial `.part` file inside `dest_dir` (accepts relative or full path within `dest_dir`).
    pub fn delete_partial_transfer(
        &self,
        dest_dir: String,
        part_file_name: String,
    ) -> Result<(), FfiCoreError> {
        let dest_path = Path::new(&dest_dir);
        if pb_storage::is_scoped_storage_root(dest_path) {
            let backend =
                pb_storage::active_scoped_storage_backend().ok_or_else(|| FfiCoreError {
                    code: "STORAGE_ERR".into(),
                    wire_code: None,
                    retryable: false,
                    message_key: "error.storage".into(),
                    detail: Some("Android Scoped Storage bridge is not registered".into()),
                })?;
            backend
                .delete_partial(&dest_dir, &part_file_name)
                .map_err(|e| FfiCoreError {
                    code: "STORAGE_ERR".into(),
                    wire_code: None,
                    retryable: false,
                    message_key: "error.storage".into(),
                    detail: Some(e.to_string()),
                })?;
            let remaining = backend.list_partials(&dest_dir).unwrap_or_default();
            if remaining.is_empty() {
                let journal_path = pb_core::engine::resolve_journal_path(
                    dest_path,
                    &self.data_dir.join("journals"),
                );
                if journal_path.exists() {
                    let _ = std::fs::remove_file(&journal_path);
                }
            }
            return Ok(());
        }
        let invalid_err = || FfiCoreError {
            code: "INVALID_PATH".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.path.invalid".into(),
            detail: Some("Invalid partial file path".into()),
        };

        let dest_path = Path::new(&dest_dir);
        if !dest_path.exists() || !dest_path.is_dir() {
            return Ok(());
        }
        if part_file_name.is_empty() || part_file_name.contains('\0') {
            return Err(invalid_err());
        }

        let canon_dest = std::fs::canonicalize(dest_path).map_err(FfiCoreError::from)?;
        let raw_input = Path::new(&part_file_name);

        let rel_path = if raw_input.is_absolute() {
            raw_input
                .strip_prefix(dest_path)
                .or_else(|_| raw_input.strip_prefix(&canon_dest))
                .map_err(|_| invalid_err())?
                .to_path_buf()
        } else {
            raw_input.to_path_buf()
        };

        let mut normalized = PathBuf::new();
        for comp in rel_path.components() {
            match comp {
                std::path::Component::Normal(seg) => normalized.push(seg),
                _ => return Err(invalid_err()),
            }
        }
        let Some(leaf_os) = normalized.file_name().and_then(|n| n.to_str()) else {
            return Err(invalid_err());
        };
        if leaf_os == ".peerbolt.journal" {
            return Err(invalid_err());
        }
        if !leaf_os.ends_with(".pbpart") {
            let mut s = normalized.into_os_string();
            s.push(".pbpart");
            normalized = PathBuf::from(s);
        }

        let target_path = canon_dest.join(&normalized);

        if let Ok(meta) = std::fs::symlink_metadata(&target_path) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(invalid_err());
            }
            let canon_parent = target_path
                .parent()
                .ok_or_else(invalid_err)
                .and_then(|p| std::fs::canonicalize(p).map_err(|_| invalid_err()))?;
            if !canon_parent.starts_with(&canon_dest) {
                return Err(invalid_err());
            }

            let journal_path = canon_dest.join(".peerbolt.journal");
            if journal_path.exists() {
                if let Ok(part_file) = std::fs::File::open(&target_path) {
                    if let Ok(mut journal) = Journal::open_or_create(&journal_path) {
                        if let Some((key, _)) =
                            journal.state().match_part_file(&part_file, meta.len())
                        {
                            let _ = journal.append_batch(
                                &[JournalRecord {
                                    record_type: JournalRecordType::FileAbort,
                                    key,
                                    seg_index: 0,
                                    hash: [0u8; 32],
                                }],
                                false,
                            );
                        }
                    }
                }
            }
            let mut last_err = None;
            for attempt in 0..6 {
                match std::fs::remove_file(&target_path) {
                    Ok(()) => {
                        last_err = None;
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        last_err = None;
                        break;
                    }
                    Err(e) => {
                        last_err = Some(e);
                        if attempt < 5 {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
            }
            if let Some(e) = last_err {
                return Err(FfiCoreError::from(e));
            }

            // Prune empty orphaned subdirectories up to (but never including) canon_dest (#28)
            let mut cur_dir = target_path.parent().map(Path::to_path_buf);
            while let Some(dir) = cur_dir {
                if dir == canon_dest || !dir.starts_with(&canon_dest) {
                    break;
                }
                if std::fs::remove_dir(&dir).is_err() {
                    break;
                }
                cur_dir = dir.parent().map(Path::to_path_buf);
            }
        }

        fn has_any_parts_recursive(dir: &Path, depth: usize) -> bool {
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
                    if has_any_parts_recursive(&entry.path(), depth + 1) {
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

        if !has_any_parts_recursive(&canon_dest, 0) {
            let journal_path = canon_dest.join(".peerbolt.journal");
            if journal_path.exists() {
                let _ = std::fs::remove_file(&journal_path);
            }
        }
        Ok(())
    }

    /// Registers a callback for discrete engine events.
    pub fn register_event_listener(
        &self,
        callback: Box<dyn Fn(FfiEngineEvent) + Send + Sync + 'static>,
    ) {
        self.event_listeners.lock().unwrap().push(callback);
    }

    /// Registers a callback for 10 Hz progress updates.
    pub fn register_progress_listener(
        &self,
        callback: Box<dyn Fn(FfiProgressTick) + Send + Sync + 'static>,
    ) {
        self.progress_listeners.lock().unwrap().push(callback);
    }

    /// Non-blocking drain of the next available discrete event.
    pub fn poll_next_event(&self) -> Option<FfiEngineEvent> {
        self.event_queue.lock().unwrap().pop_front()
    }

    /// Non-blocking read of the latest 10 Hz progress tick.
    pub fn latest_progress_tick(&self) -> Option<FfiProgressTick> {
        self.latest_tick.read().unwrap().clone()
    }

    /// Exports recorded diagnostics buffer as formatted JSON.
    pub fn get_diagnostics_json(&self) -> Result<String, FfiCoreError> {
        self.core_engine
            .diagnostics()
            .export_json()
            .map_err(|e| FfiCoreError {
                code: "DIAGNOSTICS_EXPORT_FAILED".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.diagnostics.export".into(),
                detail: Some(e.to_string()),
            })
    }

    /// Shuts down the engine instance, sending mDNS goodbye and waiting for the TCP listener
    /// socket to drop cleanly before returning so restarts rebind the same port.
    pub fn dispose(&self) -> Result<(), FfiCoreError> {
        let _ = self.cancel_tx.send(true);
        run_async(self.runtime, async {
            let mut disc = self.discovery_engine.lock().await;
            if let Some(mut d) = disc.take() {
                d.shutdown();
            }
            self.core_engine.shutdown_and_wait().await;
        });
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Global Process-Wide Singleton API Functions (§9.1, §9.3)
// ---------------------------------------------------------------------------

fn get_active_engine() -> Result<Arc<FfiEngine>, FfiCoreError> {
    let guard = ENGINE.lock().unwrap();
    guard.clone().ok_or_else(|| FfiCoreError {
        code: "ENGINE_NOT_INITIALIZED".into(),
        wire_code: None,
        retryable: false,
        message_key: "error.engine.not_initialized".into(),
        detail: Some("FfiEngine is not initialized; call engine_init first".into()),
    })
}

/// Initializes or replaces the process-wide Peerbolt engine singleton.
///
/// Safe across Flutter hot restart: cleanly disposes any previous engine without
/// leaking Tokio runtimes or listener sockets (§9.3).
pub fn engine_init(config: FfiEngineConfig) -> Result<String, FfiCoreError> {
    let rt = get_runtime()?;
    let mut guard = ENGINE.lock().unwrap();
    if let Some(existing) = guard.take() {
        let _ = existing.dispose();
    }
    let engine = Arc::new(FfiEngine::new(rt, config)?);
    let peer_id = engine.peer_id();
    *guard = Some(engine);
    Ok(peer_id)
}

/// Gracefully disposes the process-wide engine singleton (idempotent).
pub fn engine_dispose() -> Result<(), FfiCoreError> {
    let mut guard = ENGINE.lock().unwrap();
    if let Some(engine) = guard.take() {
        engine.dispose()?;
    }
    Ok(())
}

/// Returns the local TCP listener port of the process-wide engine.
pub fn engine_local_port() -> Result<u16, FfiCoreError> {
    let engine = get_active_engine()?;
    Ok(engine.local_port())
}

/// Updates visibility mode and optional expiration timer.
pub fn set_visibility(
    mode: FfiVisibilityMode,
    duration_secs: Option<u64>,
) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.set_visibility(mode, duration_secs)
}

/// Starts discovery services.
pub fn start_discovery() -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.start_discovery()
}

/// Stops discovery services.
pub fn stop_discovery() -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.stop_discovery()
}

/// Scans local network interfaces and returns their classification and addresses.
pub fn scan_local_interfaces() -> Result<Vec<FfiInterfaceInfo>, FfiCoreError> {
    let policy = pb_net::interfaces::InterfaceFilterPolicy::default();
    let ifaces = pb_net::interfaces::scan_interfaces(&policy);
    let mut out = Vec::new();
    for iface in ifaces {
        let is_5g = pb_net::scoring::probe_wifi_is_5ghz(&iface.name, &iface.if_type);
        let link_class = pb_net::scoring::classify_link(
            &iface.name,
            iface.description.as_deref(),
            &iface.if_type,
            iface.transmit_speed_bps,
            is_5g,
        );
        let mut addrs = Vec::new();
        let mut ipv4_cidrs = Vec::new();
        for v4 in &iface.ipv4 {
            addrs.push(v4.addr.to_string());
            ipv4_cidrs.push(format!("{}/{}", v4.addr, v4.prefix_len));
        }
        for v6 in &iface.ipv6 {
            addrs.push(v6.addr.to_string());
        }
        out.push(FfiInterfaceInfo {
            name: iface.name,
            friendly_name: iface.friendly_name,
            link_class: link_class.into(),
            addrs,
            ipv4_cidrs,
            is_up: iface.is_up,
        });
    }
    Ok(out)
}

/// Starts an outgoing file transfer session.
pub fn send_to_peer(
    target_addrs: Vec<String>,
    source_paths: Vec<String>,
    qr_uri: Option<String>,
) -> Result<u32, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.send_to_peer(target_addrs, source_paths, qr_uri)
}

/// Initiates an outgoing zero-copy file transfer session from mixed [`SourceInput`] items.
pub fn send_inputs_to_peer(
    target_addrs: Vec<String>,
    source_inputs: Vec<SourceInput>,
    qr_uri: Option<String>,
) -> Result<u32, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.send_inputs_to_peer(target_addrs, source_inputs, qr_uri)
}

/// Initiates an outgoing zero-copy transfer session with explicit clipboard tagging.
pub fn send_inputs_to_peer_with_options(
    target_addrs: Vec<String>,
    source_inputs: Vec<SourceInput>,
    qr_uri: Option<String>,
    is_clipboard: bool,
) -> Result<u32, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.send_inputs_to_peer_with_options(target_addrs, source_inputs, qr_uri, is_clipboard)
}

/// Accepts an incoming file transfer offer.
pub fn accept_offer(
    session: u32,
    dest_dir: Option<String>,
    collision_policy: FfiCollisionPolicy,
) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.accept_offer(session, dest_dir, collision_policy)
}

/// Declines an incoming file transfer offer.
pub fn decline_offer(session: u32, block_peer: bool) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.decline_offer(session, block_peer)
}

/// Submits user SAS confirmation for the designated session.
pub fn confirm_sas(session: u32, matches: bool) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.confirm_sas(session, matches)
}

/// Cancels an active file transfer session.
pub fn cancel_session(session: u32, delete_partial: bool) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.cancel_session(session, delete_partial)
}

/// Generates a single-use QR pairing payload URI string.
pub fn generate_qr_uri(
    ssid: String,
    psk: String,
    sec: String,
    ip: String,
    ttl_secs: u64,
) -> Result<String, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.generate_qr_uri(ssid, psk, sec, ip, ttl_secs)
}

/// Parses an `peerbolt://j?...` QR pairing URI into structured parameters.
pub fn parse_qr_uri(uri: String) -> Result<FfiQrInfo, FfiCoreError> {
    let payload = QrPairingPayload::parse_uri(&uri).map_err(|e| FfiCoreError {
        code: "INVALID_QR_URI".into(),
        wire_code: None,
        retryable: false,
        message_key: "error.qr.invalid".into(),
        detail: Some(e.to_string()),
    })?;
    Ok(FfiQrInfo {
        version: payload.version,
        ssid: Some(payload.ssid),
        psk: Some(payload.psk),
        sec: Some(payload.sec.to_string()),
        ip: payload.ip,
        port: payload.port,
        peer_id_hex: to_hex(&payload.host_pub_hash),
        nonce_hex: to_hex(&payload.pair_nonce),
    })
}

/// Probes candidate `ip:port` addresses for live reachability and peer metadata.
pub fn probe_peer(
    target_addrs: Vec<String>,
    timeout_ms: u64,
) -> Result<crate::types::FfiPeerProbeResult, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.probe_peer(target_addrs, timeout_ms)
}

/// Runs an authenticated, memory-only link speed test against candidate `ip:port` addresses (#41c / B10).
pub fn test_link_speed(
    target_addrs: Vec<String>,
    duration_ms: u64,
) -> Result<crate::types::FfiLinkSpeedTestResult, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.test_link_speed(target_addrs, duration_ms)
}

/// Starts a zero-file mutual SAS pairing session that promotes both peers to Trusted.
pub fn pair_peer(target_addrs: Vec<String>, qr_uri: Option<String>) -> Result<u32, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.pair_peer(target_addrs, qr_uri)
}

/// Lists all trusted peer records.
pub fn list_trusted_peers() -> Result<Vec<FfiTrustedPeer>, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.list_trusted_peers()
}

/// Sets or updates the trust classification level for a peer.
pub fn set_peer_trust(peer_id: String, level: FfiTrustLevel) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.set_peer_trust(peer_id, level)
}

/// Updates granular per-device auto-accept & clipboard toggles for a trusted peer.
pub fn set_peer_policy(
    peer_id: String,
    auto_accept_files: bool,
    auto_accept_clipboard: bool,
    auto_copy_clipboard: bool,
    max_session_bytes: Option<u64>,
) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.set_peer_policy(
        peer_id,
        auto_accept_files,
        auto_accept_clipboard,
        auto_copy_clipboard,
        max_session_bytes,
    )
}

/// Returns the private staging directory for ephemeral clipboard transfers.
pub fn clipboard_pending_dir() -> Result<String, FfiCoreError> {
    let engine = get_active_engine()?;
    Ok(engine.clipboard_pending_dir())
}

/// Sweeps expired files in `clipboard_pending/` older than `max_age_secs`.
pub fn sweep_clipboard_pending(max_age_secs: u64) -> Result<usize, FfiCoreError> {
    let engine = get_active_engine()?;
    Ok(engine.sweep_clipboard_pending(max_age_secs))
}

/// Removes a peer from the trust store.
pub fn forget_peer(peer_id: String) -> Result<bool, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.forget_peer(peer_id)
}

/// Lists incomplete partial transfers in `dest_dir`.
pub fn list_partial_transfers(dest_dir: String) -> Result<Vec<FfiPartialTransfer>, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.list_partial_transfers(dest_dir)
}

/// Deletes a partial `.part` file in `dest_dir`.
pub fn delete_partial_transfer(
    dest_dir: String,
    part_file_name: String,
) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.delete_partial_transfer(dest_dir, part_file_name)
}

/// Registers a callback for discrete engine events.
pub fn register_event_listener(
    callback: Box<dyn Fn(FfiEngineEvent) + Send + Sync + 'static>,
) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.register_event_listener(callback);
    Ok(())
}

/// Registers a callback for 10 Hz progress updates.
pub fn register_progress_listener(
    callback: Box<dyn Fn(FfiProgressTick) + Send + Sync + 'static>,
) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    engine.register_progress_listener(callback);
    Ok(())
}

/// Non-blocking drain of the next available discrete event.
pub fn poll_next_event() -> Option<FfiEngineEvent> {
    let guard = ENGINE.lock().unwrap();
    guard.as_ref().and_then(|e| e.poll_next_event())
}

/// Non-blocking read of the latest 10 Hz progress tick.
pub fn latest_progress_tick() -> Option<FfiProgressTick> {
    let guard = ENGINE.lock().unwrap();
    guard.as_ref().and_then(|e| e.latest_progress_tick())
}

/// Exports recorded diagnostics buffer as formatted JSON.
pub fn get_diagnostics_json() -> Result<String, FfiCoreError> {
    let engine = get_active_engine()?;
    engine.get_diagnostics_json()
}

/// Toggles global unredacted logging (§9.5, #37).
pub fn set_unredacted_logging_enabled(enabled: bool) {
    pb_core::diagnostics::set_unredacted_logging(enabled);
}

/// Appends a sanitized Flutter-side diagnostic entry to the engine's ring buffer and rolling log (#37).
pub fn append_diagnostic_log(
    level: &str,
    session: Option<u32>,
    message: String,
    detail: Option<String>,
) -> Result<(), FfiCoreError> {
    let engine = get_active_engine()?;
    let parsed_level = match level.trim().to_ascii_lowercase().as_str() {
        "debug" => pb_core::DiagnosticLevel::Debug,
        "warn" | "warning" => pb_core::DiagnosticLevel::Warn,
        "error" => pb_core::DiagnosticLevel::Error,
        _ => pb_core::DiagnosticLevel::Info,
    };
    engine
        .core_engine
        .diagnostics()
        .record(parsed_level, session, message, detail);
    Ok(())
}

/// Returns `true` when built with `--features disable-telemetry` (#39).
pub const fn is_telemetry_compiled_out() -> bool {
    pb_core::is_telemetry_compiled_out()
}

/// Updates the active thermal pressure level (`0..=3`) for adaptive stream step-down (#41e / A8).
pub fn set_thermal_pressure_level(level: u8) {
    pb_core::set_thermal_pressure_level(level);
}

/// Verifies a domain-separated Ed25519 signature over an `updates.json` payload (Phase 8 Step B1).
#[must_use]
pub fn verify_manifest_ed25519(pubkey_hex: &str, payload_utf8: &str, sig_b64: &str) -> bool {
    pb_crypto::verify_manifest_signature_encoded(pubkey_hex, payload_utf8, sig_b64)
}

#[cfg(test)]
mod require_wrapped_identity_tests {
    use super::*;

    #[test]
    fn test_require_wrapped_identity_fails_closed_without_plaintext_key() {
        let dir = std::env::temp_dir().join(format!("peerbolt_fail_closed_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let cfg = FfiEngineConfig {
            device_name: "FailClosedDevice".into(),
            download_dir: dir.join("downloads").to_string_lossy().to_string(),
            temp_dir: dir.to_string_lossy().to_string(),
            visibility: FfiVisibilityMode::Contacts,
            identity_key_hex: None,
            require_wrapped_identity: true,
            ..Default::default()
        };

        let res = {
            let rt: &'static tokio::runtime::Runtime = Box::leak(Box::new(
                tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .unwrap(),
            ));
            FfiEngine::new(rt, cfg)
        };
        let err = res
            .err()
            .expect("FfiEngine::new must fail closed when require_wrapped_identity is true");
        assert_eq!(err.code, "IDENTITY_KEYWRAP_REQUIRED");
        assert!(
            !dir.join("identity.key").exists(),
            "Refusing plaintext fallback must never write identity.key"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
