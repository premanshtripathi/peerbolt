// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Tiered discovery engine (T1 mDNS, T2 UDP broadcast, T3 subnet sweep).
//!
//! Defined in `docs/ARCHITECTURE.md`.
//! Runs multi-tiered discovery in parallel, performs deduplication into a unified peer table,
//! and emits streaming peer events.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::{broadcast, watch, RwLock};
use tracing::{debug, info, trace, warn};

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use pb_proto::{Beacon, BeaconFlags, BEACON_UDP_PORT};

use crate::error::NetError;
use crate::interfaces::{scan_interfaces, InterfaceFilterPolicy};

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// Returns true if any resolved peer address matches one of this host's own
/// interface IPs on the same TCP listen port (prevents stale mDNS/UDP echoes
/// after an engine restart from showing this device as a remote peer).
fn is_local_self_endpoint(addrs: &[SocketAddr], peer_port: u16, own_port: u16) -> bool {
    if peer_port == 0 || peer_port != own_port {
        return false;
    }
    let ifaces = scan_interfaces(&InterfaceFilterPolicy::default());
    for addr in addrs {
        let ip = addr.ip();
        if ip.is_loopback() {
            return true;
        }
        for iface in &ifaces {
            if iface.ipv4.iter().any(|v| IpAddr::V4(v.addr) == ip)
                || iface.ipv6.iter().any(|v| IpAddr::V6(v.addr) == ip)
            {
                return true;
            }
        }
    }
    false
}

/// Collects per-interface `(source_ipv4, broadcast_targets)` pairs so multi-homed hosts
/// (Wi-Fi + direct Ethernet / Thunderbolt Bridge / USB) transmit UDP beacons on every
/// active adapter instead of only the OS default-route interface.
fn collect_udp_beacon_targets(
    ifaces: &[crate::interfaces::NetworkInterface],
) -> Vec<(Ipv4Addr, Vec<Ipv4Addr>)> {
    let mut order: Vec<Ipv4Addr> = Vec::new();
    let mut targets_by_ip: HashMap<Ipv4Addr, Vec<Ipv4Addr>> = HashMap::new();
    for iface in ifaces {
        for v4 in &iface.ipv4 {
            if v4.addr.is_loopback() || v4.addr.is_unspecified() {
                continue;
            }
            let entry = targets_by_ip.entry(v4.addr).or_insert_with(|| {
                order.push(v4.addr);
                Vec::new()
            });
            let directed = crate::interfaces::calculate_broadcast(v4.addr, v4.prefix_len);
            if !directed.is_loopback() && !directed.is_unspecified() && !entry.contains(&directed) {
                entry.push(directed);
            }
            if !entry.contains(&Ipv4Addr::BROADCAST) {
                entry.push(Ipv4Addr::BROADCAST);
            }
        }
    }
    order
        .into_iter()
        .filter_map(|ip| targets_by_ip.remove(&ip).map(|t| (ip, t)))
        .collect()
}

/// Encodes binary data into RFC 4648 Base32 without padding (§4.3).
pub fn encode_base32(data: &[u8]) -> String {
    let mut out = String::new();
    let mut buffer = 0u64;
    let mut bits_left = 0;

    for &b in data {
        buffer = (buffer << 8) | (b as u64);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let index = ((buffer >> bits_left) & 0x1f) as usize;
            out.push(BASE32_ALPHABET[index] as char);
        }
    }
    if bits_left > 0 {
        let index = ((buffer << (5 - bits_left)) & 0x1f) as usize;
        out.push(BASE32_ALPHABET[index] as char);
    }
    out
}

/// Decodes RFC 4648 Base32 text into bytes.
pub fn decode_base32(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer = 0u64;
    let mut bits_left = 0;

    for c in s.chars() {
        let val = match c.to_ascii_uppercase() {
            'A'..='Z' => c.to_ascii_uppercase() as u8 - b'A',
            '2'..='7' => c as u8 - b'2' + 26,
            '=' => continue,
            _ => return None,
        };
        buffer = (buffer << 5) | (val as u64);
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xff) as u8);
        }
    }
    Some(out)
}

/// Discovery tier / mechanism that located a peer (§4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum DiscoverySource {
    /// T0: OS-native Bonjour / NSD.
    T0Native,
    /// T1: Rust mDNS service discovery (`mdns-sd`).
    T1Mdns,
    /// T2: Directed UDP broadcast on port 41318.
    T2UdpBeacon,
    /// T3: Bounded subnet TCP connect sweep.
    T3NeighbourSweep,
    /// T4: Out-of-band QR code or manual entry.
    T4Manual,
}

/// A discovered peer candidate (§4.1, §4.3).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DiscoveredPeer {
    /// 16-byte rotating ephemeral discovery token.
    pub token: [u8; 16],
    /// Human-readable display name if advertised.
    pub display_name: Option<String>,
    /// Advertised device class (e.g. "phone", "tablet", "desktop") if known.
    #[serde(default)]
    pub device_class: Option<String>,
    /// Advertised operating system family (e.g. "linux", "android", "windows", "macos") if known.
    #[serde(default)]
    pub device_os: Option<String>,
    /// Resolved reachable IP addresses and ports.
    pub addresses: Vec<SocketAddr>,
    /// Advertised listener TCP port.
    pub tcp_port: u16,
    /// Discovery mechanism that discovered this peer.
    pub source: DiscoverySource,
    /// Cipher capabilities bitmask.
    pub cipher_caps: u8,
    /// Feature bits bitmask.
    pub feature_bits: u16,
    /// Whether peer is busy in an active session.
    pub is_busy: bool,
    /// Discovery epoch counter.
    pub epoch: u64,
    /// Whether this peer advertised contacts/trusted-only mode (name omitted).
    #[serde(default)]
    pub contacts_only: bool,
    /// Last seen timestamp.
    pub last_seen: SystemTime,
}

/// Configuration parameters for the [`DiscoveryEngine`].
#[derive(Clone, Debug)]
pub struct DiscoveryConfig {
    /// Local display name (e.g. "Alice's Laptop").
    pub display_name: String,
    /// Local device class (e.g. "phone", "tablet", "desktop").
    pub device_class: String,
    /// Listener TCP port for incoming transfers.
    pub tcp_port: u16,
    /// Ephemeral 16-byte discovery token.
    pub token: [u8; 16],
    /// Discovery epoch counter (10-minute intervals).
    pub epoch: u64,
    /// Supported cipher capabilities bitmask.
    pub cipher_caps: u8,
    /// Supported feature bits bitmask.
    pub feature_bits: u16,
    /// Whether this peer is currently busy.
    pub is_busy: bool,
    /// Contacts-only mode (omits display name in beacons and mDNS).
    pub contacts_only: bool,
    /// Whether to advertise this node via mDNS registration and UDP broadcast beacons.
    /// When `false` (Hidden mode), the engine still browses/listens to discover peers.
    pub advertise: bool,
    /// Enable T1 mDNS service discovery.
    pub enable_mdns: bool,
    /// Enable T2 UDP directed broadcast beacons.
    pub enable_udp_beacon: bool,
    /// Enable T3 neighbour sweep fallback if nothing found after timeout.
    pub enable_sweep_fallback: bool,
    /// Duration of silence before triggering T3 neighbour sweep (default 8 s).
    pub sweep_timeout: Duration,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            display_name: "Peerbolt Node".to_string(),
            device_class: "desktop".to_string(),
            tcp_port: 41330,
            token: [0xaa; 16],
            epoch: 1,
            cipher_caps: pb_crypto::local_cipher_caps(),
            feature_bits: 0x03, // ZSTD | MULTIPATH
            is_busy: false,
            contacts_only: false,
            advertise: true,
            enable_mdns: true,
            enable_udp_beacon: true,
            enable_sweep_fallback: false,
            sweep_timeout: Duration::from_secs(8),
        }
    }
}

/// Lifecycle event emitted by [`DiscoveryEngine`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscoveryEvent {
    /// A peer was discovered or updated (addresses, port, metadata, or heartbeat).
    PeerUpserted(DiscoveredPeer),
    /// A peer left gracefully (mDNS goodbye) or was evicted by a newer token on the same host.
    PeerRemoved {
        /// 16-byte discovery token of the removed peer.
        token: [u8; 16],
    },
}

/// Unified deduplicating peer table.
#[derive(Default)]
pub struct PeerTable {
    peers: HashMap<[u8; 16], DiscoveredPeer>,
}

impl PeerTable {
    /// Upserts a discovered peer, deduplicating both by token and by same non-loopback host IP
    /// across restarts or listener port shifts (`41330` -> `41331`).
    ///
    /// Returns `(updated_peer, is_new, evicted_tokens)`.
    pub fn upsert_with_evictions(
        &mut self,
        incoming: DiscoveredPeer,
    ) -> (DiscoveredPeer, bool, Vec<[u8; 16]>) {
        let incoming_non_loopback_ips: HashSet<IpAddr> = incoming
            .addresses
            .iter()
            .map(|a| a.ip())
            .filter(|ip| !ip.is_loopback())
            .collect();

        // Exact token match
        if self.peers.contains_key(&incoming.token) {
            let mut evicted = Vec::new();
            if !incoming_non_loopback_ips.is_empty() {
                let stale_tokens: Vec<[u8; 16]> = self
                    .peers
                    .iter()
                    .filter(|(tok, peer)| {
                        **tok != incoming.token
                            && peer.addresses.iter().any(|a| {
                                !a.ip().is_loopback() && incoming_non_loopback_ips.contains(&a.ip())
                            })
                    })
                    .map(|(tok, _)| *tok)
                    .collect();
                for tok in stale_tokens {
                    self.peers.remove(&tok);
                    evicted.push(tok);
                }
            }

            let existing = self.peers.get_mut(&incoming.token).unwrap();
            let port_changed = existing.tcp_port != incoming.tcp_port;
            if port_changed {
                existing.addresses.retain(|a| {
                    !incoming_non_loopback_ips.contains(&a.ip()) || a.port() == incoming.tcp_port
                });
            }
            for addr in incoming.addresses {
                if !existing.addresses.contains(&addr) {
                    existing.addresses.push(addr);
                }
            }
            if let Some(name) = incoming.display_name {
                if !name.is_empty() {
                    existing.display_name = Some(name);
                }
            }
            if let Some(dc) = incoming.device_class {
                if !dc.is_empty() {
                    existing.device_class = Some(dc);
                }
            }
            if let Some(os) = incoming.device_os {
                if !os.is_empty() {
                    existing.device_os = Some(os);
                }
            }
            existing.tcp_port = incoming.tcp_port;
            if incoming.source != DiscoverySource::T3NeighbourSweep {
                existing.source = incoming.source;
            }
            existing.cipher_caps |= incoming.cipher_caps;
            existing.feature_bits |= incoming.feature_bits;
            existing.is_busy = incoming.is_busy;
            existing.epoch = incoming.epoch;
            existing.contacts_only = incoming.contacts_only;
            if incoming.contacts_only {
                existing.display_name = None;
            }
            existing.last_seen = SystemTime::now();
            return (existing.clone(), false, evicted);
        }

        // Same non-loopback host IP with a different token (restart, visibility toggle, or port shift)
        let mut evicted = Vec::new();
        let mut prior: Option<DiscoveredPeer> = None;

        if !incoming_non_loopback_ips.is_empty() {
            let matching_tokens: Vec<[u8; 16]> = self
                .peers
                .iter()
                .filter(|(_, peer)| {
                    peer.addresses.iter().any(|a| {
                        !a.ip().is_loopback() && incoming_non_loopback_ips.contains(&a.ip())
                    })
                })
                .map(|(tok, _)| *tok)
                .collect();

            // Never let a lower-fidelity T3 sweep pseudo-token evict a verified mDNS/UDP peer
            if incoming.source == DiscoverySource::T3NeighbourSweep && !matching_tokens.is_empty() {
                if let Some(existing) = self.peers.get_mut(&matching_tokens[0]) {
                    existing.last_seen = SystemTime::now();
                    return (existing.clone(), false, Vec::new());
                }
            }

            for tok in matching_tokens {
                if let Some(old_peer) = self.peers.remove(&tok) {
                    evicted.push(tok);
                    let replace_prior = prior
                        .as_ref()
                        .map(|p| old_peer.last_seen >= p.last_seen)
                        .unwrap_or(true);
                    if replace_prior {
                        prior = Some(old_peer);
                    }
                }
            }
        }

        let mut merged = incoming;
        if let Some(prev) = prior {
            if !merged.contacts_only && merged.display_name.as_deref().unwrap_or("").is_empty() {
                merged.display_name = prev.display_name;
            }
            if merged.device_class.as_deref().unwrap_or("").is_empty() {
                merged.device_class = prev.device_class;
            }
            if merged.device_os.as_deref().unwrap_or("").is_empty() {
                merged.device_os = prev.device_os;
            }
        }

        self.peers.insert(merged.token, merged.clone());
        (merged, true, evicted)
    }

    /// Upserts a discovered peer, merging newly discovered addresses.
    /// Returns `(updated_peer, is_new)`.
    pub fn upsert(&mut self, incoming: DiscoveredPeer) -> (DiscoveredPeer, bool) {
        let (peer, is_new, _) = self.upsert_with_evictions(incoming);
        (peer, is_new)
    }

    /// Removes a peer by its 16-byte discovery token, returning the removed entry if present.
    pub fn remove(&mut self, token: &[u8; 16]) -> Option<DiscoveredPeer> {
        self.peers.remove(token)
    }

    /// Removes peers whose `last_seen` timestamp is older than `max_age`,
    /// returning their 16-byte discovery tokens.
    /// Returns `(token, addresses)` for peers whose `last_seen` is older than `max_age`.
    pub fn stale_candidates(&self, max_age: Duration) -> Vec<([u8; 16], Vec<SocketAddr>)> {
        let now = SystemTime::now();
        self.peers
            .iter()
            .filter(|(_, peer)| {
                now.duration_since(peer.last_seen)
                    .map(|age| age > max_age)
                    .unwrap_or(false)
            })
            .map(|(tok, peer)| (*tok, peer.addresses.clone()))
            .collect()
    }

    /// Refreshes `last_seen` for a peer that responded to an active liveness probe.
    pub fn touch(&mut self, token: &[u8; 16]) {
        if let Some(peer) = self.peers.get_mut(token) {
            peer.last_seen = SystemTime::now();
        }
    }

    /// Refreshes `last_seen` and returns a clone of the updated peer so downstream
    /// listeners (such as `pb-ffi`) reset their own staleness timers.
    pub fn touch_and_clone(&mut self, token: &[u8; 16]) -> Option<DiscoveredPeer> {
        let peer = self.peers.get_mut(token)?;
        peer.last_seen = SystemTime::now();
        Some(peer.clone())
    }

    /// Removes a peer only if its `last_seen` timestamp is still older than `max_age`,
    /// preventing a slow probe from evicting a peer that sent a fresh beacon mid-probe.
    pub fn remove_if_stale(
        &mut self,
        token: &[u8; 16],
        max_age: Duration,
    ) -> Option<DiscoveredPeer> {
        let is_stale = self
            .peers
            .get(token)
            .and_then(|peer| SystemTime::now().duration_since(peer.last_seen).ok())
            .map(|age| age > max_age)
            .unwrap_or(false);
        if is_stale {
            self.peers.remove(token)
        } else {
            None
        }
    }

    /// Removes peers whose `last_seen` timestamp is older than `max_age`.
    pub fn prune_stale(&mut self, max_age: Duration) -> Vec<[u8; 16]> {
        let now = SystemTime::now();
        let expired: Vec<[u8; 16]> = self
            .peers
            .iter()
            .filter(|(_, peer)| {
                now.duration_since(peer.last_seen)
                    .map(|age| age > max_age)
                    .unwrap_or(false)
            })
            .map(|(tok, _)| *tok)
            .collect();
        for tok in &expired {
            self.peers.remove(tok);
        }
        expired
    }

    /// Finds a peer token matching the 4-byte mDNS instance name prefix.
    pub fn find_token_by_prefix(&self, prefix: [u8; 4]) -> Option<[u8; 16]> {
        self.peers.keys().find(|tok| tok[0..4] == prefix).copied()
    }

    /// Returns a snapshot of all discovered peers.
    pub fn all_peers(&self) -> Vec<DiscoveredPeer> {
        self.peers.values().cloned().collect()
    }
}

/// Multi-tiered discovery engine.
pub struct DiscoveryEngine {
    config: DiscoveryConfig,
    peer_table: Arc<RwLock<PeerTable>>,
    event_tx: broadcast::Sender<DiscoveredPeer>,
    lifecycle_tx: broadcast::Sender<DiscoveryEvent>,
    cancel_tx: watch::Sender<bool>,
    mdns_daemon: Option<ServiceDaemon>,
    mdns_fullname: Option<String>,
}

fn parse_mdns_instance_prefix(fullname: &str) -> Option<[u8; 4]> {
    let instance = fullname.split('.').next()?;
    if instance.len() != 8 {
        return None;
    }
    let mut out = [0u8; 4];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&instance[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

impl DiscoveryEngine {
    /// Starts the multi-tiered discovery engine with the given configuration.
    pub async fn start(config: DiscoveryConfig) -> Result<Self, NetError> {
        let peer_table = Arc::new(RwLock::new(PeerTable::default()));
        let (event_tx, _) = broadcast::channel(128);
        let (lifecycle_tx, _) = broadcast::channel(128);
        let (cancel_tx, mut udp_cancel_rx) = watch::channel(false);

        let mut mdns_daemon = None;
        let mut mdns_fullname = None;

        // 1. T1 mDNS initialization
        if config.enable_mdns {
            match ServiceDaemon::new() {
                Ok(daemon) => {
                    let service_type = "_peerbolt._tcp.local.";
                    if config.advertise {
                        let instance_name = format!(
                            "{:02x}{:02x}{:02x}{:02x}",
                            config.token[0], config.token[1], config.token[2], config.token[3]
                        );
                        let host_name = format!("{}.local.", instance_name);
                        let token_b32 = encode_base32(&config.token);

                        let c_val = format!("{:02x}", config.cipher_caps);
                        let f_val = format!("{:04x}", config.feature_bits);
                        let m_val = if config.is_busy { "1" } else { "0" };
                        let e_val = config.epoch.to_string();

                        let mut properties = vec![
                            ("v", "1"),
                            ("t", &token_b32),
                            ("c", &c_val),
                            ("f", &f_val),
                            ("m", m_val),
                            ("e", &e_val),
                        ];
                        let name_str = config.display_name.clone();
                        let class_str = config.device_class.clone();
                        if config.contacts_only {
                            properties.push(("co", "1"));
                        } else {
                            properties.push(("n", &name_str));
                        }
                        if !class_str.is_empty() {
                            properties.push(("d", &class_str));
                        }
                        properties.push(("o", std::env::consts::OS));

                        // Register mDNS service
                        let ifaces = scan_interfaces(&InterfaceFilterPolicy::default());
                        let mut local_ips: Vec<String> = ifaces
                            .iter()
                            .flat_map(|i| i.ipv4.iter().map(|v| v.addr.to_string()))
                            .collect();
                        local_ips.sort();
                        local_ips.dedup();
                        if local_ips.is_empty() {
                            local_ips.push(Ipv4Addr::LOCALHOST.to_string());
                        }
                        let local_ips_csv = local_ips.join(",");

                        match ServiceInfo::new(
                            service_type,
                            &instance_name,
                            &host_name,
                            local_ips_csv.as_str(),
                            config.tcp_port,
                            &properties[..],
                        ) {
                            Ok(svc_info) => {
                                let svc_info = svc_info.enable_addr_auto();
                                let fullname = svc_info.get_fullname().to_string();
                                if let Err(e) = daemon.register(svc_info) {
                                    warn!("Failed to register mDNS service: {}", e);
                                } else {
                                    debug!(
                                        "Registered mDNS service {} ({})",
                                        instance_name, fullname
                                    );
                                    mdns_fullname = Some(fullname);
                                }
                            }
                            Err(e) => warn!("Failed to create ServiceInfo: {}", e),
                        }
                    }

                    // Browse for mDNS services
                    match daemon.browse(service_type) {
                        Ok(receiver) => {
                            let table_clone = Arc::clone(&peer_table);
                            let tx_clone = event_tx.clone();
                            let lifecycle_clone = lifecycle_tx.clone();
                            let mut mdns_cancel_rx = cancel_tx.subscribe();
                            let own_token = config.token;
                            let own_port = config.tcp_port;

                            tokio::spawn(async move {
                                let mut fullname_to_token: HashMap<String, [u8; 16]> =
                                    HashMap::new();
                                loop {
                                    let event = tokio::select! {
                                        _ = mdns_cancel_rx.changed() => break,
                                        res = receiver.recv_async() => match res {
                                            Ok(ev) => ev,
                                            Err(_) => break,
                                        },
                                    };
                                    match event {
                                        ServiceEvent::ServiceResolved(info) => {
                                            let fullname = info.get_fullname().to_string();
                                            trace!("mDNS resolved service: {}", fullname);

                                            let token_str = info.get_property_val_str("t");
                                            let parsed_token = token_str
                                                .and_then(decode_base32)
                                                .and_then(|bytes| bytes.try_into().ok());

                                            let token = match parsed_token {
                                                Some(t) => t,
                                                None => continue,
                                            };

                                            // Ignore own service announcements
                                            if token == own_token {
                                                continue;
                                            }

                                            let display_name = info
                                                .get_property_val_str("n")
                                                .map(|s| s.to_string());
                                            let device_class = info
                                                .get_property_val_str("d")
                                                .filter(|s| !s.is_empty())
                                                .map(|s| s.to_string());
                                            let device_os = info
                                                .get_property_val_str("o")
                                                .filter(|s| !s.is_empty())
                                                .map(|s| s.to_string());
                                            let cipher_caps = info
                                                .get_property_val_str("c")
                                                .and_then(|s| u8::from_str_radix(s, 16).ok())
                                                .unwrap_or(0x02);
                                            let feature_bits = info
                                                .get_property_val_str("f")
                                                .and_then(|s| u16::from_str_radix(s, 16).ok())
                                                .unwrap_or(0);
                                            let is_busy =
                                                info.get_property_val_str("m") == Some("1");
                                            let epoch = info
                                                .get_property_val_str("e")
                                                .and_then(|s| s.parse::<u64>().ok())
                                                .unwrap_or(1);
                                            let contacts_only = info.get_property_val_str("co")
                                                == Some("1")
                                                || display_name.is_none();

                                            let mut addrs = Vec::new();
                                            for ip in info.get_addresses() {
                                                if ip.is_loopback() {
                                                    continue;
                                                }
                                                if let IpAddr::V6(v6) = ip {
                                                    if (v6.segments()[0] & 0xffc0) == 0xfe80 {
                                                        continue;
                                                    }
                                                }
                                                addrs.push(SocketAddr::new(*ip, info.get_port()));
                                            }
                                            if addrs.is_empty() {
                                                continue;
                                            }

                                            fullname_to_token.insert(fullname, token);

                                            let peer = DiscoveredPeer {
                                                token,
                                                display_name,
                                                device_class,
                                                device_os,
                                                addresses: addrs,
                                                tcp_port: info.get_port(),
                                                source: DiscoverySource::T1Mdns,
                                                cipher_caps,
                                                feature_bits,
                                                is_busy,
                                                epoch,
                                                contacts_only,
                                                last_seen: SystemTime::now(),
                                            };

                                            if is_local_self_endpoint(
                                                &peer.addresses,
                                                peer.tcp_port,
                                                own_port,
                                            ) {
                                                trace!(
                                                    "Ignoring mDNS self-echo on own IP:port ({:?})",
                                                    peer.addresses
                                                );
                                                continue;
                                            }

                                            let (updated, _, evicted) = table_clone
                                                .write()
                                                .await
                                                .upsert_with_evictions(peer);
                                            for old_tok in evicted {
                                                let _ = lifecycle_clone.send(
                                                    DiscoveryEvent::PeerRemoved { token: old_tok },
                                                );
                                            }
                                            let _ = tx_clone.send(updated.clone());
                                            let _ = lifecycle_clone
                                                .send(DiscoveryEvent::PeerUpserted(updated));
                                        }
                                        ServiceEvent::ServiceRemoved(_ty, fullname) => {
                                            debug!("mDNS service removed: {}", fullname);
                                            let mut table = table_clone.write().await;
                                            let removed_token =
                                                fullname_to_token.remove(&fullname).or_else(|| {
                                                    parse_mdns_instance_prefix(&fullname)
                                                        .and_then(|p| table.find_token_by_prefix(p))
                                                });
                                            if let Some(tok) = removed_token {
                                                if tok != own_token && table.remove(&tok).is_some()
                                                {
                                                    let _ = lifecycle_clone.send(
                                                        DiscoveryEvent::PeerRemoved { token: tok },
                                                    );
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            });
                        }
                        Err(e) => warn!("Failed to browse mDNS services: {}", e),
                    }

                    mdns_daemon = Some(daemon);
                }
                Err(e) => warn!("Failed to initialize mDNS daemon: {}", e),
            }
        }

        // 2. T2 UDP Directed Broadcast
        if config.enable_udp_beacon {
            let table_clone = Arc::clone(&peer_table);
            let tx_clone = event_tx.clone();
            let lifecycle_clone = lifecycle_tx.clone();
            let config_clone = config.clone();

            tokio::spawn(async move {
                // Fallback sender socket + per-interface sockets for multi-homed broadcast egress
                let send_socket = if config_clone.advertise {
                    match UdpSocket::bind("0.0.0.0:0").await {
                        Ok(s) => {
                            let _ = s.set_broadcast(true);
                            Some(s)
                        }
                        Err(e) => {
                            warn!("Failed to bind UDP beacon transmitter socket: {}", e);
                            None
                        }
                    }
                } else {
                    None
                };
                let mut iface_send_sockets: HashMap<Ipv4Addr, UdpSocket> = HashMap::new();

                // Receiver socket on 41318 with reuse options
                let recv_socket = match create_udp_listener(BEACON_UDP_PORT) {
                    Ok(s) => Some(s),
                    Err(e) => {
                        warn!(
                            "Could not bind UDP beacon listener on port {}: {}",
                            BEACON_UDP_PORT, e
                        );
                        None
                    }
                };

                let mut beacon_interval = tokio::time::interval(Duration::from_millis(2000));
                let mut rate_limit: HashMap<IpAddr, (Instant, u32)> = HashMap::new();
                let mut recv_buf = [0u8; 256];

                loop {
                    tokio::select! {
                        _ = udp_cancel_rx.changed() => {
                            debug!("UDP discovery engine stopping");
                            break;
                        }

                        // Periodic broadcast send
                        _ = beacon_interval.tick() => {
                            if config_clone.advertise {
                                let ifaces = scan_interfaces(&InterfaceFilterPolicy::default());
                                let per_iface = collect_udp_beacon_targets(&ifaces);
                                let active_ips: HashSet<Ipv4Addr> =
                                    per_iface.iter().map(|(ip, _)| *ip).collect();
                                iface_send_sockets.retain(|ip, _| active_ips.contains(ip));

                                let flags = BeaconFlags::from_bits(
                                    BeaconFlags::LISTENING
                                        | if config_clone.is_busy { BeaconFlags::BUSY } else { 0 }
                                        | if config_clone.contacts_only { BeaconFlags::CONTACTS_ONLY } else { 0 },
                                ).unwrap_or_default();

                                let beacon = Beacon {
                                    version: 1,
                                    flags,
                                    tcp_port: config_clone.tcp_port,
                                    token: config_clone.token,
                                    epoch: config_clone.epoch,
                                    display_name: if config_clone.contacts_only {
                                        String::new()
                                    } else {
                                        let raw = config_clone.display_name.as_str();
                                        if raw.len() <= 48 {
                                            raw.to_string()
                                        } else {
                                            let mut end = 48;
                                            while end > 0 && !raw.is_char_boundary(end) {
                                                end -= 1;
                                            }
                                            raw[..end].to_string()
                                        }
                                    },
                                };

                                if let Ok(encoded) = beacon.encode() {
                                    let mut sent_any = false;
                                    let mut stale_bind_ips: Vec<Ipv4Addr> = Vec::new();
                                    for (local_ip, targets) in &per_iface {
                                        if !iface_send_sockets.contains_key(local_ip) {
                                            if let Ok(sock) = UdpSocket::bind(SocketAddr::new(
                                                IpAddr::V4(*local_ip),
                                                0,
                                            ))
                                            .await
                                            {
                                                let _ = sock.set_broadcast(true);
                                                iface_send_sockets.insert(*local_ip, sock);
                                            }
                                        }
                                        if let Some(sock) = iface_send_sockets.get(local_ip) {
                                            let mut iface_ok = false;
                                            for &bcast in targets {
                                                let target =
                                                    SocketAddr::new(IpAddr::V4(bcast), BEACON_UDP_PORT);
                                                if sock.send_to(&encoded, target).await.is_ok() {
                                                    iface_ok = true;
                                                    sent_any = true;
                                                }
                                            }
                                            if !iface_ok {
                                                stale_bind_ips.push(*local_ip);
                                            }
                                        } else if let Some(ref fallback) = send_socket {
                                            for &bcast in targets {
                                                let target =
                                                    SocketAddr::new(IpAddr::V4(bcast), BEACON_UDP_PORT);
                                                if fallback.send_to(&encoded, target).await.is_ok() {
                                                    sent_any = true;
                                                }
                                            }
                                        }
                                    }
                                    for ip in stale_bind_ips {
                                        iface_send_sockets.remove(&ip);
                                    }
                                    if !sent_any {
                                        if let Some(ref fallback) = send_socket {
                                            let _ = fallback
                                                .send_to(
                                                    &encoded,
                                                    SocketAddr::new(
                                                        IpAddr::V4(Ipv4Addr::BROADCAST),
                                                        BEACON_UDP_PORT,
                                                    ),
                                                )
                                                .await;
                                        }
                                    }
                                }
                            }
                        }

                        // Datagram receive
                        res = async {
                            if let Some(ref s) = recv_socket {
                                s.recv_from(&mut recv_buf).await
                            } else {
                                std::future::pending().await
                            }
                        } => {
                            if let Ok((len, src)) = res {
                                // 1. Rate limiting: max 10 pkts/sec per source IP (§4.3)
                                let now = Instant::now();
                                let entry = rate_limit.entry(src.ip()).or_insert((now, 0));
                                if now.duration_since(entry.0) < Duration::from_secs(1) {
                                    if entry.1 >= 10 {
                                        trace!("Dropping rate-limited beacon from {}", src);
                                        continue;
                                    }
                                    entry.1 += 1;
                                } else {
                                    *entry = (now, 1);
                                }

                                // 2. Decode and validate
                                if len != 128 {
                                    trace!("Dropping beacon with invalid length: {}", len);
                                    continue;
                                }

                                if let Ok(beacon) = Beacon::decode_slice(&recv_buf[..len]) {
                                    // Drop own tokens (§4.3)
                                    if beacon.token == config_clone.token {
                                        continue;
                                    }

                                    let target_addr = SocketAddr::new(src.ip(), beacon.tcp_port);
                                    if is_local_self_endpoint(&[target_addr], beacon.tcp_port, config_clone.tcp_port) {
                                        trace!("Ignoring UDP beacon self-echo from {}", target_addr);
                                        continue;
                                    }
                                    let peer = DiscoveredPeer {
                                        token: beacon.token,
                                        display_name: if beacon.display_name.is_empty() {
                                            None
                                        } else {
                                            Some(beacon.display_name)
                                        },
                                        device_class: None,
                                        addresses: vec![target_addr],
                                        tcp_port: beacon.tcp_port,
                                        source: DiscoverySource::T2UdpBeacon,
                                        cipher_caps: config_clone.cipher_caps,
                                        feature_bits: 0,
                                        is_busy: beacon.flags.is_busy(),
                                        epoch: beacon.epoch,
                                        contacts_only: beacon.flags.is_contacts_only(),
                                        last_seen: SystemTime::now(),
                                        device_os: None,
                                    };

                                    let (updated, _, evicted) = table_clone
                                        .write()
                                        .await
                                        .upsert_with_evictions(peer);
                                    for old_tok in evicted {
                                        let _ = lifecycle_clone
                                            .send(DiscoveryEvent::PeerRemoved { token: old_tok });
                                    }
                                    let _ = tx_clone.send(updated.clone());
                                    let _ = lifecycle_clone
                                        .send(DiscoveryEvent::PeerUpserted(updated));
                                }
                            }
                        }
                    }
                }
            });
        }

        // 3. T3 Subnet Sweep Fallback (optional)
        if config.enable_sweep_fallback {
            let table_clone = Arc::clone(&peer_table);
            let tx_clone = event_tx.clone();
            let lifecycle_clone = lifecycle_tx.clone();
            let mut sweep_cancel_rx = cancel_tx.subscribe();
            let sweep_port = config.tcp_port;
            let sweep_timeout = config.sweep_timeout;

            tokio::spawn(async move {
                tokio::select! {
                    _ = sweep_cancel_rx.changed() => return,
                    _ = tokio::time::sleep(sweep_timeout) => {}
                }
                if !table_clone.read().await.all_peers().is_empty() {
                    return;
                }

                info!(
                    "No peers discovered after {:?}; initiating T3 subnet sweep fallback",
                    sweep_timeout
                );
                let ifaces = scan_interfaces(&InterfaceFilterPolicy::default());
                for iface in ifaces {
                    for v4 in iface.ipv4 {
                        if v4.prefix_len >= 24 && v4.addr.is_private() {
                            sweep_subnet(
                                v4.addr,
                                v4.prefix_len,
                                sweep_port,
                                &table_clone,
                                &tx_clone,
                                &lifecycle_clone,
                            )
                            .await;
                        }
                    }
                }
            });
        }

        // Periodic stale-peer pruner: probe silent peers (>5 s) across all known addresses.
        // - Live TCP connect refreshes `last_seen` AND emits `PeerUpserted` so `pb-ffi` resets its
        //   timer (zero live-peer flapping).
        // - Immediate `ConnectionRefused` (TCP RST) across all addresses evicts immediately (~5 s).
        // - Transient timeouts (Wi-Fi power-save) get one retry before eviction (~7-8 s).
        {
            let table_prune = Arc::clone(&peer_table);
            let lifecycle_prune = lifecycle_tx.clone();
            let mut cancel_prune = cancel_tx.subscribe();
            let stale_ttl = config.sweep_timeout.min(Duration::from_secs(5));
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_millis(1500));
                let mut probe_timeouts: HashMap<[u8; 16], u8> = HashMap::new();
                interval.tick().await;
                loop {
                    tokio::select! {
                        _ = cancel_prune.changed() => {
                            if *cancel_prune.borrow() {
                                break;
                            }
                        }
                        _ = interval.tick() => {
                            let candidates = table_prune.read().await.stale_candidates(stale_ttl);
                            let active_stale: std::collections::HashSet<[u8; 16]> =
                                candidates.iter().map(|(tok, _)| *tok).collect();
                            probe_timeouts.retain(|tok, _| active_stale.contains(tok));

                            for (tok, mut addrs) in candidates {
                                addrs.sort_by_key(|a| if a.is_ipv4() { 0u8 } else { 1u8 });
                                addrs.truncate(4);

                                let mut alive = false;
                                let mut saw_refused = false;
                                let mut saw_timeout = false;

                                for addr in addrs {
                                    match tokio::time::timeout(
                                        Duration::from_millis(900),
                                        tokio::net::TcpStream::connect(addr),
                                    )
                                    .await
                                    {
                                        Ok(Ok(_)) => {
                                            alive = true;
                                            break;
                                        }
                                        Ok(Err(e))
                                            if e.kind() == std::io::ErrorKind::ConnectionRefused =>
                                        {
                                            saw_refused = true;
                                        }
                                        Ok(Err(_)) | Err(_) => {
                                            saw_timeout = true;
                                        }
                                    }
                                }

                                if alive {
                                    probe_timeouts.remove(&tok);
                                    if let Some(refreshed) =
                                        table_prune.write().await.touch_and_clone(&tok)
                                    {
                                        let _ = lifecycle_prune
                                            .send(DiscoveryEvent::PeerUpserted(refreshed));
                                    }
                                } else {
                                    let evict_now = if saw_refused && !saw_timeout {
                                        true
                                    } else {
                                        let fails = probe_timeouts.entry(tok).or_insert(0);
                                        *fails = fails.saturating_add(1);
                                        *fails >= 2
                                    };
                                    if evict_now {
                                        probe_timeouts.remove(&tok);
                                        if table_prune
                                            .write()
                                            .await
                                            .remove_if_stale(&tok, stale_ttl)
                                            .is_some()
                                        {
                                            let _ = lifecycle_prune
                                                .send(DiscoveryEvent::PeerRemoved { token: tok });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            });
        }

        Ok(Self {
            config,
            peer_table,
            event_tx,
            lifecycle_tx,
            cancel_tx,
            mdns_daemon,
            mdns_fullname,
        })
    }

    /// Subscribes to the unified stream of discovered peer events.
    pub fn subscribe(&self) -> broadcast::Receiver<DiscoveredPeer> {
        self.event_tx.subscribe()
    }

    /// Subscribes to the full discovery lifecycle stream (upserts and instant/evicted removals).
    pub fn subscribe_events(&self) -> broadcast::Receiver<DiscoveryEvent> {
        self.lifecycle_tx.subscribe()
    }

    /// Returns a watch receiver notified when this discovery engine shuts down.
    pub fn cancel_receiver(&self) -> watch::Receiver<bool> {
        self.cancel_tx.subscribe()
    }

    /// Returns a shared handle to the underlying peer table for stale-peer pruning.
    pub fn peer_table(&self) -> Arc<RwLock<PeerTable>> {
        Arc::clone(&self.peer_table)
    }

    /// Returns a reference to the discovery configuration.
    pub fn config(&self) -> &DiscoveryConfig {
        &self.config
    }

    /// Returns a current snapshot of all deduplicated peers in the peer table.
    pub async fn get_peers(&self) -> Vec<DiscoveredPeer> {
        self.peer_table.read().await.all_peers()
    }

    /// Stops the discovery engine, sends an mDNS goodbye packet (`TTL=0`), and shuts down tasks.
    pub fn shutdown(&mut self) {
        let _ = self.cancel_tx.send(true);
        if let Some(daemon) = self.mdns_daemon.take() {
            if let Some(fullname) = self.mdns_fullname.take() {
                if let Ok(rx) = daemon.unregister(&fullname) {
                    let _ = rx.recv_timeout(Duration::from_millis(150));
                }
            }
            let _ = daemon.shutdown();
        }
    }
}

impl Drop for DiscoveryEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Helper to create a cross-platform UDP socket bound to port with `SO_REUSEADDR` / `SO_REUSEPORT`.
fn create_udp_listener(port: u16) -> Result<UdpSocket, std::io::Error> {
    use socket2::{Domain, Protocol, SockAddr, Socket, Type};

    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(all(unix, not(target_os = "solaris"), not(target_os = "illumos")))]
    let _ = socket.set_reuse_port(true);
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;

    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port);
    socket.bind(&SockAddr::from(bind_addr))?;

    let std_socket: std::net::UdpSocket = socket.into();
    UdpSocket::from_std(std_socket)
}

/// Performs a bounded TCP sweep on a /24 subnet.
async fn sweep_subnet(
    local_ip: Ipv4Addr,
    prefix_len: u8,
    port: u16,
    table: &Arc<RwLock<PeerTable>>,
    tx: &broadcast::Sender<DiscoveredPeer>,
    lifecycle_tx: &broadcast::Sender<DiscoveryEvent>,
) {
    if prefix_len < 24 {
        return; // Bound to /24 max
    }

    let octets = local_ip.octets();
    for host in 1..255 {
        if host == octets[3] {
            continue;
        }
        let target_ip = Ipv4Addr::new(octets[0], octets[1], octets[2], host);
        let target_addr = SocketAddr::new(IpAddr::V4(target_ip), port);

        let connect_fut = TcpStream::connect(target_addr);
        if let Ok(Ok(_stream)) = tokio::time::timeout(Duration::from_millis(300), connect_fut).await
        {
            debug!("T3 Sweep found responsive listener at {}", target_addr);
            let mut pseudo_token = [0u8; 16];
            pseudo_token[0..4].copy_from_slice(&target_ip.octets());

            let peer = DiscoveredPeer {
                token: pseudo_token,
                display_name: None,
                device_class: None,
                addresses: vec![target_addr],
                tcp_port: port,
                source: DiscoverySource::T3NeighbourSweep,
                cipher_caps: 0x03,
                feature_bits: 0,
                is_busy: false,
                epoch: 1,
                contacts_only: false,
                last_seen: SystemTime::now(),
                device_os: None,
            };

            let (updated, _, evicted) = table.write().await.upsert_with_evictions(peer);
            for old_tok in evicted {
                let _ = lifecycle_tx.send(DiscoveryEvent::PeerRemoved { token: old_tok });
            }
            let _ = tx.send(updated.clone());
            let _ = lifecycle_tx.send(DiscoveryEvent::PeerUpserted(updated));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_base32_roundtrip() {
        let data = [
            0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66,
            0x77, 0x88,
        ];
        let encoded = encode_base32(&data);
        assert_eq!(encoded.len(), 26);

        let decoded = decode_base32(&encoded).unwrap();
        assert_eq!(decoded, data);
    }

    #[test]
    fn test_peer_table_dedup_and_merge() {
        let mut table = PeerTable::default();
        let token = [0x42; 16];
        let addr1: SocketAddr = "192.168.1.10:41330".parse().unwrap();
        let addr2: SocketAddr = "192.168.2.10:41330".parse().unwrap();

        let p1 = DiscoveredPeer {
            token,
            display_name: Some("Alice".to_string()),
            device_class: None,
            addresses: vec![addr1],
            tcp_port: 41330,
            source: DiscoverySource::T2UdpBeacon,
            cipher_caps: 0x03,
            feature_bits: 0,
            is_busy: false,
            epoch: 1,
            contacts_only: false,
            last_seen: SystemTime::now(),
            device_os: None,
        };

        let (_, is_new) = table.upsert(p1);
        assert!(is_new);
        assert_eq!(table.all_peers().len(), 1);

        // Second discovery event from mDNS with additional address
        let p2 = DiscoveredPeer {
            token,
            display_name: Some("Alice".to_string()),
            device_class: None,
            addresses: vec![addr2],
            tcp_port: 41330,
            source: DiscoverySource::T1Mdns,
            cipher_caps: 0x03,
            feature_bits: 0,
            is_busy: false,
            epoch: 1,
            contacts_only: false,
            last_seen: SystemTime::now(),
            device_os: None,
        };

        let (updated, is_new2) = table.upsert(p2);
        assert!(!is_new2);
        assert_eq!(table.all_peers().len(), 1);
        assert_eq!(updated.addresses.len(), 2);
        assert!(updated.addresses.contains(&addr1));
        assert!(updated.addresses.contains(&addr2));
    }

    #[test]
    fn test_peer_table_dedup_same_host_port_shift_and_token_rollover() {
        let mut table = PeerTable::default();
        let token1 = [0x11; 16];
        let token2 = [0x22; 16];
        let addr_41330: SocketAddr = "192.168.1.50:41330".parse().unwrap();
        let addr_53331: SocketAddr = "192.168.1.50:53331".parse().unwrap();

        let p1 = DiscoveredPeer {
            token: token1,
            display_name: Some("Linux Laptop".to_string()),
            device_class: Some("desktop".to_string()),
            device_os: Some("linux".to_string()),
            addresses: vec![addr_41330],
            tcp_port: 41330,
            source: DiscoverySource::T1Mdns,
            cipher_caps: 0x03,
            feature_bits: 0x03,
            is_busy: false,
            epoch: 1,
            contacts_only: false,
            last_seen: SystemTime::now(),
        };
        let (_, is_new1, evicted1) = table.upsert_with_evictions(p1);
        assert!(is_new1);
        assert!(evicted1.is_empty());

        // Host restarts on port 53331 with a new ephemeral token (UDP arrives before mDNS)
        let p2 = DiscoveredPeer {
            token: token2,
            display_name: Some("Linux Laptop".to_string()),
            device_class: None,
            device_os: None,
            addresses: vec![addr_53331],
            tcp_port: 53331,
            source: DiscoverySource::T2UdpBeacon,
            cipher_caps: 0x03,
            feature_bits: 0,
            is_busy: false,
            epoch: 1,
            contacts_only: false,
            last_seen: SystemTime::now(),
        };
        let (updated, is_new2, evicted2) = table.upsert_with_evictions(p2);
        assert!(is_new2);
        assert_eq!(evicted2, vec![token1]);
        assert_eq!(table.all_peers().len(), 1);
        assert_eq!(updated.token, token2);
        assert_eq!(updated.tcp_port, 53331);
        assert_eq!(updated.addresses, vec![addr_53331]);
        assert_eq!(updated.device_class.as_deref(), Some("desktop"));
        assert_eq!(updated.device_os.as_deref(), Some("linux"));
    }

    #[test]
    fn test_peer_table_remove_and_prefix_lookup() {
        let mut table = PeerTable::default();
        let mut token = [0xaa; 16];
        token[0..4].copy_from_slice(&[0xde, 0xad, 0xbe, 0xef]);
        let peer = DiscoveredPeer {
            token,
            display_name: Some("Phone".to_string()),
            device_class: Some("phone".to_string()),
            device_os: Some("android".to_string()),
            addresses: vec!["192.168.1.77:41330".parse().unwrap()],
            tcp_port: 41330,
            source: DiscoverySource::T1Mdns,
            cipher_caps: 0x03,
            feature_bits: 0x03,
            is_busy: false,
            epoch: 1,
            contacts_only: false,
            last_seen: SystemTime::now(),
        };
        table.upsert(peer);
        let prefix = parse_mdns_instance_prefix("deadbeef._peerbolt._tcp.local.").unwrap();
        assert_eq!(table.find_token_by_prefix(prefix), Some(token));
        assert!(table.remove(&token).is_some());
        assert!(table.all_peers().is_empty());
    }
}

#[cfg(test)]
mod multi_iface_beacon_tests {
    use super::*;
    use crate::interfaces::{Ipv4NetInfo, NetworkInterface};

    fn make_iface(name: &str, ip: Ipv4Addr, prefix_len: u8) -> NetworkInterface {
        let mask_u32 = if prefix_len == 0 {
            0
        } else {
            !((1u32 << (32 - prefix_len)) - 1)
        };
        let bcast = crate::interfaces::calculate_broadcast(ip, prefix_len);
        NetworkInterface {
            index: 1,
            name: name.to_string(),
            friendly_name: None,
            description: None,
            if_type: "Ethernet".to_string(),
            is_up: true,
            is_loopback: false,
            ipv4: vec![Ipv4NetInfo {
                addr: ip,
                prefix_len,
                netmask: Ipv4Addr::from(mask_u32),
                broadcast: bcast,
            }],
            ipv6: vec![],
            transmit_speed_bps: Some(1_000_000_000),
            receive_speed_bps: Some(1_000_000_000),
        }
    }

    #[test]
    fn test_collect_udp_beacon_targets_multi_homed_and_apipa() {
        let ifaces = vec![
            make_iface("wlan0", Ipv4Addr::new(192, 168, 1, 20), 24),
            make_iface("eth0", Ipv4Addr::new(169, 254, 12, 34), 16),
            make_iface("thunderbolt0", Ipv4Addr::new(169, 254, 88, 9), 16),
            make_iface("lo", Ipv4Addr::LOCALHOST, 8),
        ];
        let targets = collect_udp_beacon_targets(&ifaces);
        assert_eq!(targets.len(), 3);
        assert_eq!(
            targets[0],
            (
                Ipv4Addr::new(192, 168, 1, 20),
                vec![Ipv4Addr::new(192, 168, 1, 255), Ipv4Addr::BROADCAST]
            )
        );
        assert_eq!(
            targets[1],
            (
                Ipv4Addr::new(169, 254, 12, 34),
                vec![Ipv4Addr::new(169, 254, 255, 255), Ipv4Addr::BROADCAST]
            )
        );
        assert_eq!(
            targets[2],
            (
                Ipv4Addr::new(169, 254, 88, 9),
                vec![Ipv4Addr::new(169, 254, 255, 255), Ipv4Addr::BROADCAST]
            )
        );
    }
}
