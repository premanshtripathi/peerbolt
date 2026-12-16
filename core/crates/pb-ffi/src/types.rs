// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! FFI-safe flat data transfer objects and conversions.
//!
//! Defined in `docs/PLAN_V2.md` (§9.1, §9.2, §9.3).
//! All types are owned, flat structs and enums with zero lifetimes or generic parameters,
//! ensuring clean and frictionless binding generation by `flutter_rust_bridge` v2.

use std::fmt;
use std::time::UNIX_EPOCH;

use pb_core::error::CoreError;
use pb_core::events::{EngineEvent, PathStat, ProgressTick, SessionState};
use pb_crypto::identity::PeerId;
use pb_crypto::trust::TrustLevel;
use pb_net::discovery::DiscoveredPeer;
use pb_net::scoring::LinkClass;
use pb_proto::frame::WireErrorCode;
use pb_proto::messages::CollisionPolicy;
use serde::{Deserialize, Serialize};

/// Helper function to format bytes as lowercase hex.
pub fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{:02x}", b);
    }
    out
}

/// Helper function to parse hex string into bytes.
pub fn from_hex(s: &str) -> Result<Vec<u8>, FfiCoreError> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return Err(FfiCoreError {
            code: "INVALID_HEX".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.hex.invalid_len".into(),
            detail: Some("Hex string length must be even".into()),
        });
    }
    (0..s.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| FfiCoreError {
                code: "INVALID_HEX".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.hex.invalid_char".into(),
                detail: Some(e.to_string()),
            })
        })
        .collect()
}

/// Helper function to parse PeerId from either 32-char hex or 26-char Base32.
pub fn parse_peer_id(s: &str) -> Result<PeerId, FfiCoreError> {
    let s = s.trim();
    if s.len() == 32 {
        if let Ok(bytes) = from_hex(s) {
            if bytes.len() == 16 {
                let mut arr = [0u8; 16];
                arr.copy_from_slice(&bytes);
                return Ok(PeerId(arr));
            }
        }
    }
    PeerId::from_base32(s).map_err(|e| FfiCoreError {
        code: "INVALID_PEER_ID".into(),
        wire_code: None,
        retryable: false,
        message_key: "error.peer_id.invalid".into(),
        detail: Some(format!("Invalid Peer ID '{s}': {e}")),
    })
}

/// Standardized FFI error transfer object (§9.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiCoreError {
    /// Categorical error code (e.g. `WIRE_ERROR`, `CONNECTION_ERROR`).
    pub code: String,
    /// Optional underlying protocol wire code.
    pub wire_code: Option<u8>,
    /// Whether the operation can be retried.
    pub retryable: bool,
    /// Localization translation key for UI presentation.
    pub message_key: String,
    /// Detailed diagnostic information (privacy redacted where appropriate).
    pub detail: Option<String>,
}

impl fmt::Display for FfiCoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "FfiCoreError({}: {})",
            self.code,
            self.detail.as_deref().unwrap_or(&self.message_key)
        )
    }
}

impl std::error::Error for FfiCoreError {}

impl From<CoreError> for FfiCoreError {
    fn from(err: CoreError) -> Self {
        match err {
            CoreError::Wire {
                code,
                message,
                retryable,
            } => FfiCoreError {
                code: match code {
                    WireErrorCode::Unknown(raw) => format!("Unknown(0x{raw:02X})"),
                    other => format!("{other:?}"),
                },
                wire_code: Some(code.as_u8()),
                retryable,
                message_key: match code {
                    WireErrorCode::Unknown(_) => "error.wire.unknown".into(),
                    other => format!("error.wire.{other:?}").to_lowercase(),
                },
                detail: Some(message),
            },
            CoreError::SessionNotFound(session) => FfiCoreError {
                code: "SESSION_NOT_FOUND".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.session_not_found".into(),
                detail: Some(format!("Session {session} not found")),
            },
            CoreError::InvalidState(msg) => FfiCoreError {
                code: "INVALID_STATE".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.invalid_state".into(),
                detail: Some(msg),
            },
            CoreError::Limiter(msg) => FfiCoreError {
                code: "LIMITER_EXCEEDED".into(),
                wire_code: Some(WireErrorCode::Busy.as_u8()),
                retryable: true,
                message_key: "error.limiter".into(),
                detail: Some(msg),
            },
            CoreError::Connection(msg) => FfiCoreError {
                code: "CONNECTION_ERROR".into(),
                wire_code: Some(WireErrorCode::Timeout.as_u8()),
                retryable: true,
                message_key: "error.connection".into(),
                detail: Some(msg),
            },
            CoreError::Handshake(msg) => FfiCoreError {
                code: "HANDSHAKE_ERROR".into(),
                wire_code: Some(WireErrorCode::Auth.as_u8()),
                retryable: false,
                message_key: "error.handshake".into(),
                detail: Some(msg),
            },
            CoreError::Auth(msg) => FfiCoreError {
                code: "AUTH_ERROR".into(),
                wire_code: Some(WireErrorCode::Auth.as_u8()),
                retryable: false,
                message_key: "error.auth".into(),
                detail: Some(msg),
            },
            CoreError::Storage(msg) => FfiCoreError {
                code: "STORAGE_ERROR".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.storage".into(),
                detail: Some(msg),
            },
            CoreError::Transfer(msg) => FfiCoreError {
                code: "TRANSFER_ERROR".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.transfer".into(),
                detail: Some(msg),
            },
            CoreError::Cancelled => FfiCoreError {
                code: "CANCELLED".into(),
                wire_code: Some(WireErrorCode::Cancelled.as_u8()),
                retryable: false,
                message_key: "error.cancelled".into(),
                detail: None,
            },
            CoreError::Panic(msg) => FfiCoreError {
                code: "PANIC".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.panic".into(),
                detail: Some(msg),
            },
            CoreError::Other(msg) => FfiCoreError {
                code: "OTHER".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.other".into(),
                detail: Some(msg),
            },
        }
    }
}

impl From<std::io::Error> for FfiCoreError {
    fn from(err: std::io::Error) -> Self {
        FfiCoreError {
            code: "IO_ERROR".into(),
            wire_code: None,
            retryable: false,
            message_key: "error.io".into(),
            detail: Some(err.to_string()),
        }
    }
}

impl From<pb_net::error::NetError> for FfiCoreError {
    fn from(err: pb_net::error::NetError) -> Self {
        FfiCoreError {
            code: "NET_ERROR".into(),
            wire_code: None,
            retryable: true,
            message_key: "error.net".into(),
            detail: Some(err.to_string()),
        }
    }
}

/// Device discovery visibility mode (§4.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FfiVisibilityMode {
    /// Discoverable by all local network peers.
    Everyone,
    /// Discoverable only by paired contacts (display name omitted from beacon).
    #[default]
    Contacts,
    /// Undiscoverable (mDNS and UDP beacons disabled).
    Hidden,
}

/// Engine configuration DTO (§9.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiEngineConfig {
    /// Desired TCP listener port (0 for automatic fallback across 41330..=41349).
    pub listen_port: u16,
    /// Friendly device name (e.g. "Alice's MacBook").
    pub device_name: String,
    /// Device classification string (e.g. "laptop", "phone").
    pub device_class: String,
    /// Default destination directory for incoming downloads.
    pub download_dir: String,
    /// Temporary scratch directory for incomplete staging.
    pub temp_dir: String,
    /// Initial network visibility mode.
    pub visibility: FfiVisibilityMode,
    /// Default file collision policy for incoming transfers.
    #[serde(default)]
    pub default_collision_policy: FfiCollisionPolicy,
    /// Optional 64-char hex 32-byte identity secret unwrapped by platform hardware keystore.
    #[serde(default, skip_serializing)]
    pub identity_key_hex: Option<String>,
    /// Optional coarse local OS version string (e.g. "Android 13", "Windows 11", "Ubuntu 26.04").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_os_version: Option<String>,
    /// When true, refuse plaintext `identity.key` fallback if `identity_key_hex` is absent.
    #[serde(default)]
    pub require_wrapped_identity: bool,
}

impl Default for FfiEngineConfig {
    fn default() -> Self {
        Self {
            listen_port: 0,
            device_name: "Peerbolt Device".into(),
            device_class: "desktop".into(),
            download_dir: "./Downloads".into(),
            temp_dir: "./tmp".into(),
            visibility: FfiVisibilityMode::Everyone,
            default_collision_policy: FfiCollisionPolicy::AutoRename,
            identity_key_hex: None,
            local_os_version: None,
            require_wrapped_identity: false,
        }
    }
}

/// Hardware link classification (§4.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FfiLinkClass {
    /// Thunderbolt / USB4 high-speed peer connection (Rank 1).
    ThunderboltOrUsb4,
    /// Multi-gigabit wired Ethernet 2.5 Gbps+ (Rank 2).
    WiredEthernet2_5GPlus,
    /// Standard Gigabit wired Ethernet 1 Gbps (Rank 3).
    WiredEthernet1G,
    /// USB tethering connection (Rank 4).
    UsbTether,
    /// Wi-Fi Direct or P2P link (Rank 5).
    WifiDirectOrP2p,
    /// 5 GHz or 6 GHz Wi-Fi (Rank 6).
    Wifi5or6GHz,
    /// 2.4 GHz Wi-Fi or Fast Ethernet <= 100 Mbps (Rank 7).
    Wifi2_4GHzOrFastEthernet,
}

impl From<LinkClass> for FfiLinkClass {
    fn from(c: LinkClass) -> Self {
        match c {
            LinkClass::ThunderboltOrUsb4 => Self::ThunderboltOrUsb4,
            LinkClass::WiredEthernet2_5GPlus => Self::WiredEthernet2_5GPlus,
            LinkClass::WiredEthernet1G => Self::WiredEthernet1G,
            LinkClass::UsbTether => Self::UsbTether,
            LinkClass::WifiDirectOrP2p => Self::WifiDirectOrP2p,
            LinkClass::Wifi5or6GHz => Self::Wifi5or6GHz,
            LinkClass::Wifi2_4GHzOrFastEthernet => Self::Wifi2_4GHzOrFastEthernet,
        }
    }
}

impl From<FfiLinkClass> for LinkClass {
    fn from(c: FfiLinkClass) -> Self {
        match c {
            FfiLinkClass::ThunderboltOrUsb4 => Self::ThunderboltOrUsb4,
            FfiLinkClass::WiredEthernet2_5GPlus => Self::WiredEthernet2_5GPlus,
            FfiLinkClass::WiredEthernet1G => Self::WiredEthernet1G,
            FfiLinkClass::UsbTether => Self::UsbTether,
            FfiLinkClass::WifiDirectOrP2p => Self::WifiDirectOrP2p,
            FfiLinkClass::Wifi5or6GHz => Self::Wifi5or6GHz,
            FfiLinkClass::Wifi2_4GHzOrFastEthernet => Self::Wifi2_4GHzOrFastEthernet,
        }
    }
}

/// Per-link telemetry statistics (§9.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiPathStat {
    /// Link hardware classification.
    pub class: FfiLinkClass,
    /// Measured throughput on this path in bits per second.
    pub speed_bps: u64,
    /// Measured round-trip latency in milliseconds.
    pub rtt_ms: u16,
    /// Number of active connections over this path.
    pub connections: u8,
}

impl From<PathStat> for FfiPathStat {
    fn from(p: PathStat) -> Self {
        Self {
            class: p.class.into(),
            speed_bps: p.speed_bps,
            rtt_ms: p.rtt_ms,
            connections: p.connections,
        }
    }
}

/// Lifecycle state machine for a Peerbolt transfer session (§6.5, §9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FfiSessionState {
    /// Connecting candidate network paths via Happy Eyeballs racing.
    Connecting,
    /// Pre-frame Noise XX / NNpsk0 cryptographic handshake in progress.
    Handshaking,
    /// Handshake completed; awaiting SAS code verification or QR confirmation.
    WaitingForSas,
    /// Offer sent/received; awaiting accept or decline decision.
    WaitingForAccept,
    /// Streaming and validating manifest pages.
    Manifest,
    /// Streaming file chunks and pack blocks over multiplexed data streams.
    Streaming,
    /// Verifying file BLAKE3 roots and finalizing local sinks.
    Verifying,
    /// Session paused by user or policy.
    Paused,
    /// Link loss detected; attempting path re-racing and session resumption.
    Reconnecting,
    /// Transfer successfully finished and verified.
    Completed,
    /// Session cancelled by user or caller.
    Cancelled,
    /// Unrecoverable session failure.
    Failed,
}

impl From<SessionState> for FfiSessionState {
    fn from(s: SessionState) -> Self {
        match s {
            SessionState::Connecting => Self::Connecting,
            SessionState::Handshaking => Self::Handshaking,
            SessionState::WaitingForSas => Self::WaitingForSas,
            SessionState::WaitingForAccept => Self::WaitingForAccept,
            SessionState::Manifest => Self::Manifest,
            SessionState::Streaming => Self::Streaming,
            SessionState::Verifying => Self::Verifying,
            SessionState::Paused => Self::Paused,
            SessionState::Reconnecting => Self::Reconnecting,
            SessionState::Completed => Self::Completed,
            SessionState::Cancelled => Self::Cancelled,
            SessionState::Failed => Self::Failed,
        }
    }
}

/// Decoupled 10 Hz numeric progress snapshot (§9.2).
///
/// Contains NO heap strings in the tick to ensure zero alloc/copy overhead across FFI boundaries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiProgressTick {
    /// Local session handle (not the 16-byte wire ID).
    pub session: u32,
    /// Current session lifecycle state.
    pub state: FfiSessionState,
    /// Total bytes successfully transferred and written so far.
    pub bytes_done: u64,
    /// Total bytes expected for this transfer session.
    pub bytes_total: u64,
    /// Whether `bytes_total` is final (`false` while sender is still scanning directories).
    pub total_is_final: bool,
    /// Total files successfully verified and stored.
    pub files_done: u32,
    /// Total files declared in manifest.
    pub files_total: u32,
    /// Instantaneous speed estimate in bits per second (EMA alpha=0.2 at 10 Hz).
    pub speed_bps: u64,
    /// Estimated time to completion in seconds (slower EMA alpha=0.05; `None` during initial 2s).
    pub eta_seconds: Option<u32>,
    /// Per-path statistics for active connections.
    pub paths: Vec<FfiPathStat>,
}

impl From<ProgressTick> for FfiProgressTick {
    fn from(t: ProgressTick) -> Self {
        Self {
            session: t.session,
            state: t.state.into(),
            bytes_done: t.bytes_done,
            bytes_total: t.bytes_total,
            total_is_final: t.total_is_final,
            files_done: t.files_done,
            files_total: t.files_total,
            speed_bps: t.speed_bps,
            eta_seconds: t.eta_seconds,
            paths: t.paths.into_iter().map(Into::into).collect(),
        }
    }
}

/// Trust classification levels for remote devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FfiTrustLevel {
    /// First contact, unverified device.
    Unknown = 0,
    /// Verified via SAS confirmation or QR code pairing.
    Verified = 1,
    /// Verified device explicitly trusted by the user, eligible for auto-accept within limits.
    Trusted = 2,
    /// Explicitly blocked device; all offers and connections refused.
    Blocked = 3,
}

impl From<TrustLevel> for FfiTrustLevel {
    fn from(l: TrustLevel) -> Self {
        match l {
            TrustLevel::Unknown => Self::Unknown,
            TrustLevel::Verified => Self::Verified,
            TrustLevel::Trusted => Self::Trusted,
            TrustLevel::Blocked => Self::Blocked,
        }
    }
}

impl From<FfiTrustLevel> for TrustLevel {
    fn from(l: FfiTrustLevel) -> Self {
        match l {
            FfiTrustLevel::Unknown => Self::Unknown,
            FfiTrustLevel::Verified => Self::Verified,
            FfiTrustLevel::Trusted => Self::Trusted,
            FfiTrustLevel::Blocked => Self::Blocked,
        }
    }
}

impl TryFrom<u8> for FfiTrustLevel {
    type Error = FfiCoreError;

    fn try_from(val: u8) -> Result<Self, Self::Error> {
        match val {
            0 => Ok(Self::Unknown),
            1 => Ok(Self::Verified),
            2 => Ok(Self::Trusted),
            3 => Ok(Self::Blocked),
            other => Err(FfiCoreError {
                code: "INVALID_TRUST_LEVEL".into(),
                wire_code: None,
                retryable: false,
                message_key: "error.trust_level.invalid".into(),
                detail: Some(format!("Invalid trust level integer: {other}")),
            }),
        }
    }
}

/// Collision resolution policy for incoming file naming conflicts (§6.8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FfiCollisionPolicy {
    /// Append numeric index suffix ` (1)` before file extension.
    #[default]
    AutoRename,
    /// Skip transmission of conflicting file.
    Skip,
    /// Overwrite existing destination file.
    Overwrite,
}

impl From<CollisionPolicy> for FfiCollisionPolicy {
    fn from(p: CollisionPolicy) -> Self {
        match p {
            CollisionPolicy::AutoRename => Self::AutoRename,
            CollisionPolicy::Skip => Self::Skip,
            CollisionPolicy::Overwrite => Self::Overwrite,
        }
    }
}

impl From<FfiCollisionPolicy> for CollisionPolicy {
    fn from(p: FfiCollisionPolicy) -> Self {
        match p {
            FfiCollisionPolicy::AutoRename => Self::AutoRename,
            FfiCollisionPolicy::Skip => Self::Skip,
            FfiCollisionPolicy::Overwrite => Self::Overwrite,
        }
    }
}

fn default_peer_device_class() -> String {
    "desktop".to_string()
}

/// Discovered peer candidate DTO (§9.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiPeerInfo {
    /// 16-byte rotating ephemeral discovery token or peer ID formatted as hex.
    pub peer_id_hex: String,
    /// Human-readable advertised device name.
    pub display_name: String,
    /// Advertised device class (e.g. "phone", "tablet", "desktop").
    #[serde(default = "default_peer_device_class")]
    pub device_class: String,
    /// Advertised operating system family (e.g. "linux", "android", "windows", "macos").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_os: Option<String>,
    /// Candidate socket addresses (`ip:port`).
    pub addresses: Vec<String>,
    /// Best estimated link hardware class.
    pub best_link_class: FfiLinkClass,
    /// Timestamp when this peer was last observed (milliseconds since Unix epoch).
    pub last_seen_epoch_ms: u64,
    /// Whether this peer matched a `Trusted` device in the local trust store.
    #[serde(default)]
    pub is_trusted: bool,
    /// Matched persistent 16-byte Peer ID hex when resolved via trusted discovery token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trusted_peer_id_hex: Option<String>,
}

impl From<DiscoveredPeer> for FfiPeerInfo {
    fn from(p: DiscoveredPeer) -> Self {
        let last_seen_epoch_ms = p
            .last_seen
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let best_link_class =
            pb_net::scoring::infer_link_class_for_addrs(None, &p.addresses).into();

        Self {
            peer_id_hex: to_hex(&p.token),
            display_name: p.display_name.unwrap_or_else(|| "Unknown Peer".into()),
            device_class: p.device_class.unwrap_or_else(default_peer_device_class),
            device_os: p.device_os,
            addresses: p.addresses.iter().map(|a| a.to_string()).collect(),
            best_link_class,
            last_seen_epoch_ms,
            is_trusted: false,
            trusted_peer_id_hex: None,
        }
    }
}

/// Discrete low-frequency engine events (§9.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FfiEngineEvent {
    /// A new peer was discovered on local network interfaces.
    PeerFound(FfiPeerInfo),
    /// Attributes or addresses of an existing peer were updated.
    PeerUpdated(FfiPeerInfo),
    /// Peer announcement expired or was removed.
    PeerLost {
        /// 16-byte token or peer ID hex.
        peer_id_hex: String,
    },
    /// Remote peer presented an incoming file transfer offer.
    IncomingOffer {
        /// Session identifier.
        session: u32,
        /// Derived remote Peer ID string.
        peer_id: String,
        /// Advertised display name.
        peer_name: String,
        /// Current trust classification.
        trust_level: FfiTrustLevel,
        /// Root files and folders in preview.
        root_names: Vec<String>,
        /// Estimated number of files.
        files_est: u64,
        /// Estimated number of directories.
        dirs_est: u64,
        /// Estimated total bytes.
        bytes_est: u64,
        /// Whether any offered file has executable permissions.
        has_executables_hint: bool,
        /// Whether this offer is an ephemeral clipboard payload.
        #[serde(default)]
        is_clipboard: bool,
    },
    /// Noise handshake completed and SAS codes are ready for mutual confirmation.
    SasReady {
        /// Session identifier.
        session: u32,
        /// Remote Peer ID string.
        peer_id: String,
        /// Advertised display name.
        peer_name: String,
        /// 6-digit numeric SAS code.
        digits: String,
        /// 4-word mnemonic SAS code.
        words: String,
        /// Red warning flag: remote key changed compared to previous pairing record.
        key_changed_warning: bool,
    },
    /// Session lifecycle state transitioned.
    SessionState {
        /// Session identifier.
        session: u32,
        /// New session lifecycle state.
        state: FfiSessionState,
        /// Optional human-readable or redacted transition detail.
        detail: Option<String>,
        /// Authenticated remote peer device class observed during handshake.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peer_device_class: Option<String>,
        /// Authenticated remote peer OS family observed during handshake.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peer_device_os: Option<String>,
    },
    /// Zero-file mutual pairing completed and peer was promoted to Trusted.
    PeerPaired {
        /// Session identifier.
        session: u32,
        /// Remote Peer ID string.
        peer_id: String,
        /// Verified remote peer display name.
        peer_name: String,
        /// Resulting trust level.
        trust_level: FfiTrustLevel,
    },
    /// Transfer session successfully completed and verified.
    SessionCompleted {
        /// Session identifier.
        session: u32,
        /// Total files transferred.
        files: u64,
        /// Total bytes transferred.
        bytes: u64,
        /// Total files in the session manifest (including skipped files).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        files_total: Option<u32>,
        /// Total bytes in the session manifest (including skipped files).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bytes_total: Option<u64>,
        /// Authenticated remote peer device class observed during handshake.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peer_device_class: Option<String>,
        /// Authenticated remote peer OS family observed during handshake.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peer_device_os: Option<String>,
        /// Coarse remote peer OS version from encrypted Noise XX handshake.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peer_os_version: Option<String>,
        /// Remote peer application version from encrypted Noise XX handshake.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peer_app_version: Option<String>,
        /// Negotiated Noise cipher suite ("AES-256-GCM" or "ChaCha20-Poly1305").
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cipher_suite: Option<String>,
        /// Active Snow crypto resolver stack.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crypto_resolver: Option<String>,
        /// Whether Zstd compression was applied during the session.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        zstd_used: Option<bool>,
        /// Actual payload bytes transferred on the wire.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wire_bytes: Option<u64>,
        /// Peak concurrent data streams used in this session.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        streams_peak: Option<u8>,
        /// Number of hash retries (`SEGMENT_NACK`) during the session.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hash_retries: Option<u32>,
        /// Logical bytes restored from existing partial files on resume.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resumed_bytes: Option<u64>,
        /// Per-stage bottleneck attribution summary (#41c / B2).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stage_attribution: Option<Box<pb_transfer::StageAttributionSummary>>,
        /// Kernel TCP socket telemetry summary on Linux/Android (#41c / B3).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tcp_stats: Option<Box<pb_net::tcp_info::TcpSocketStats>>,
        /// Number of symlinks skipped during source scanning (#41e / D5).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skipped_symlinks: Option<u64>,
    },
    /// Non-fatal operational warning.
    Warning {
        /// Associated session handle if applicable.
        session: Option<u32>,
        /// Warning description.
        message: String,
    },
    /// Session or engine error event.
    Error(FfiCoreError),
}

impl From<EngineEvent> for FfiEngineEvent {
    fn from(e: EngineEvent) -> Self {
        match e {
            EngineEvent::PeerFound(p) => FfiEngineEvent::PeerFound(p.into()),
            EngineEvent::PeerUpdated(p) => FfiEngineEvent::PeerUpdated(p.into()),
            EngineEvent::PeerLost(token) => FfiEngineEvent::PeerLost {
                peer_id_hex: to_hex(&token),
            },
            EngineEvent::IncomingOffer {
                session,
                peer_id,
                peer_name,
                trust_level,
                summary,
                is_clipboard,
            } => FfiEngineEvent::IncomingOffer {
                session,
                peer_id: peer_id.to_string(),
                peer_name,
                trust_level: trust_level.into(),
                root_names: summary.root_names,
                files_est: summary.files_est,
                dirs_est: summary.dirs_est,
                bytes_est: summary.bytes_est,
                has_executables_hint: summary.has_executables_hint,
                is_clipboard,
            },
            EngineEvent::SasReady {
                session,
                peer_id,
                peer_name,
                digits,
                words,
                key_changed_warning,
            } => FfiEngineEvent::SasReady {
                session,
                peer_id: peer_id.to_string(),
                peer_name,
                digits,
                words,
                key_changed_warning,
            },
            EngineEvent::PeerPaired {
                session,
                peer_id,
                peer_name,
                trust_level,
            } => FfiEngineEvent::PeerPaired {
                session,
                peer_id: peer_id.to_string(),
                peer_name,
                trust_level: trust_level.into(),
            },
            EngineEvent::SessionStateChanged {
                session,
                state,
                detail,
            } => FfiEngineEvent::SessionState {
                session,
                state: state.into(),
                detail,
                peer_device_class: None,
                peer_device_os: None,
            },
            EngineEvent::SessionCompleted {
                session,
                files,
                bytes,
            } => FfiEngineEvent::SessionCompleted {
                session,
                files,
                bytes,
                files_total: None,
                bytes_total: None,
                peer_device_class: None,
                peer_device_os: None,
                peer_os_version: None,
                peer_app_version: None,
                cipher_suite: None,
                crypto_resolver: None,
                zstd_used: None,
                wire_bytes: None,
                streams_peak: None,
                hash_retries: None,
                resumed_bytes: None,
                stage_attribution: None,
                tcp_stats: None,
                skipped_symlinks: None,
            },
            EngineEvent::Warning { session, message } => {
                FfiEngineEvent::Warning { session, message }
            }
            EngineEvent::Error {
                session: _,
                code,
                retryable,
                message,
            } => FfiEngineEvent::Error(FfiCoreError {
                code: match code {
                    WireErrorCode::Unknown(raw) => format!("Unknown(0x{raw:02X})"),
                    other => format!("{other:?}"),
                },
                wire_code: Some(code.as_u8()),
                retryable,
                message_key: match code {
                    WireErrorCode::Unknown(_) => "error.wire.unknown".into(),
                    other => format!("error.wire.{other:?}").to_lowercase(),
                },
                detail: Some(message),
            }),
        }
    }
}

/// Metadata for a partially downloaded file available for resumption (§6.11, §9.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiPartialTransfer {
    /// 16-byte persistent file key hex.
    pub file_key_hex: String,
    /// Destination base file name (without `.part`).
    pub file_name: String,
    /// Absolute or relative path to the `.part` file on disk.
    pub part_path: String,
    /// Number of 8 MiB segments verified and recorded in sidecar journal.
    pub completed_segments: u32,
    /// Total expected segments.
    pub total_segments: u32,
    /// Total expected byte size.
    pub bytes_total: u64,
}

/// Network interface descriptor (§4.4, §9.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiInterfaceInfo {
    /// OS interface name (e.g. `eth0`, `en0`).
    pub name: String,
    /// Human-friendly interface name where available.
    pub friendly_name: Option<String>,
    /// Link hardware class.
    pub link_class: FfiLinkClass,
    /// Assigned IPv4 and IPv6 addresses.
    pub addrs: Vec<String>,
    /// Assigned IPv4 addresses with CIDR prefix lengths (e.g. `10.21.217.128/21`).
    #[serde(default)]
    pub ipv4_cidrs: Vec<String>,
    /// Whether interface is currently administratively and operationally UP.
    pub is_up: bool,
}

/// Parsed QR code pairing parameters (§4.8, §9.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiQrInfo {
    /// QR schema version (always 1).
    pub version: u32,
    /// Wi-Fi hotspot SSID if included.
    pub ssid: Option<String>,
    /// Wi-Fi passphrase if included.
    pub psk: Option<String>,
    /// Wireless security protocol (`wpa2` or `sae`).
    pub sec: Option<String>,
    /// Remote host IP address.
    pub ip: String,
    /// Remote host listener TCP port.
    pub port: u16,
    /// 32-byte hash of host static public key (hex).
    pub peer_id_hex: String,
    /// 16-byte single-use pairing nonce (hex).
    pub nonce_hex: String,
}

/// Stored trusted peer record (§5.6, §9.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiTrustedPeer {
    /// 16-byte Peer ID hex.
    pub peer_id_hex: String,
    /// Last seen human-readable display name.
    pub display_name: String,
    /// Trust level classification.
    pub trust_level: FfiTrustLevel,
    /// Last seen timestamp (milliseconds since Unix epoch).
    pub last_seen_epoch_ms: u64,
    /// Whether regular files/folders from this trusted peer auto-accept without prompting.
    #[serde(default)]
    pub auto_accept_files: bool,
    /// Whether ephemeral clipboard transfers from this trusted peer auto-accept without prompting.
    #[serde(default)]
    pub auto_accept_clipboard: bool,
    /// Whether received clipboard payloads auto-copy to the OS clipboard when permitted.
    #[serde(default)]
    pub auto_copy_clipboard: bool,
    /// Maximum auto-accept session size in bytes.
    #[serde(default)]
    pub max_session_bytes: u64,
}

/// Result of an authenticated, memory-only link speed test (#41c / B10).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiLinkSpeedTestResult {
    /// Concrete `ip:port` address tested.
    pub resolved_addr: String,
    /// Remote peer display name if available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_name: Option<String>,
    /// Negotiated Noise cipher suite.
    pub cipher_suite: String,
    /// Measured TCP + Hello RTT in milliseconds.
    pub rtt_ms: u16,
    /// Total bytes confirmed received in memory.
    pub bytes_transferred: u64,
    /// Streaming duration in milliseconds.
    pub duration_ms: u64,
    /// Raw link throughput in bits per second.
    pub throughput_bps: u64,
    /// Kernel TCP RTT in microseconds (Linux/Android).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel_rtt_us: Option<u32>,
    /// TCP retransmits during burst (Linux/Android).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tcp_retransmits: Option<u32>,
    /// Congestion window in segments (Linux/Android).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snd_cwnd: Option<u32>,
    /// Kernel-estimated delivery rate in bits per second (Linux/Android).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_rate_bps: Option<u64>,
}

/// Result of probing a remote peer for reachability and identity before sending/pairing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiPeerProbeResult {
    /// Concrete `ip:port` address that answered the probe.
    pub resolved_addr: String,
    /// Measured TCP + Hello round-trip time in milliseconds.
    pub rtt_ms: u16,
    /// Cryptographic 16-byte Peer ID hex.
    pub peer_id_hex: String,
    /// Responder's display name if available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Responder's device class (e.g. `"desktop"`, `"phone"`).
    pub device_class: String,
    /// Responder's OS family (e.g. `"linux"`, `"android"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_os: Option<String>,
    /// Responder's coarse OS version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os_version: Option<String>,
    /// Responder's application version string.
    pub app_version: String,
    /// Current local trust level for this peer.
    pub trust_level: FfiTrustLevel,
    /// True if remote peer is in `Trusted Only` mode and withheld its display name.
    #[serde(default)]
    pub visibility_restricted: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex_conversion_roundtrip() {
        let bytes = [0x00, 0x12, 0xab, 0xcd, 0xef, 0xff];
        let hex = to_hex(&bytes);
        assert_eq!(hex, "0012abcdefff");
        let decoded = from_hex(&hex).expect("decode hex");
        assert_eq!(decoded, bytes);

        // Odd length error
        assert!(from_hex("abc").is_err());
        // Invalid char error
        assert!(from_hex("00zz").is_err());
    }

    #[test]
    fn test_parse_peer_id_hex_and_base32() {
        let raw = [0x42u8; 16];
        let pid = PeerId(raw);
        let b32 = pid.to_base32();
        let hex = to_hex(&raw);

        let parsed_b32 = parse_peer_id(&b32).expect("parse b32");
        assert_eq!(parsed_b32, pid);

        let parsed_hex = parse_peer_id(&hex).expect("parse hex");
        assert_eq!(parsed_hex, pid);

        assert!(parse_peer_id("invalid-id").is_err());
    }

    #[test]
    fn test_enum_conversions() {
        assert_eq!(
            FfiLinkClass::from(LinkClass::ThunderboltOrUsb4),
            FfiLinkClass::ThunderboltOrUsb4
        );
        assert_eq!(
            LinkClass::from(FfiLinkClass::WiredEthernet1G),
            LinkClass::WiredEthernet1G
        );

        assert_eq!(
            FfiSessionState::from(SessionState::Streaming),
            FfiSessionState::Streaming
        );

        assert_eq!(
            FfiTrustLevel::from(TrustLevel::Trusted),
            FfiTrustLevel::Trusted
        );
        assert_eq!(
            TrustLevel::from(FfiTrustLevel::Blocked),
            TrustLevel::Blocked
        );

        assert_eq!(
            FfiCollisionPolicy::from(CollisionPolicy::AutoRename),
            FfiCollisionPolicy::AutoRename
        );
        assert_eq!(
            CollisionPolicy::from(FfiCollisionPolicy::Overwrite),
            CollisionPolicy::Overwrite
        );
    }
}
