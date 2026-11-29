//! Tiered discovery engine (T1 mDNS, T2 UDP broadcast, T3 subnet sweep).
//!
//! Defined in `docs/PLAN_V2.md` (§4.1, §4.2, §4.3).
//! Runs multi-tiered discovery in parallel, performs deduplication into a unified peer table,
//! and emits streaming peer events.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::{broadcast, oneshot, RwLock};
use tracing::{debug, info, trace, warn};

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use ss_proto::{Beacon, BeaconFlags, BEACON_UDP_PORT};

use crate::error::NetError;
use crate::interfaces::{scan_interfaces, InterfaceFilterPolicy};

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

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
    /// T2: Directed UDP broadcast on port 53318.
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
            display_name: "SecureShare Node".to_string(),
            device_class: "desktop".to_string(),
            tcp_port: 53330,
            token: [0xaa; 16],
            epoch: 1,
            cipher_caps: 0x03,  // AES-HW | ChaCha20
            feature_bits: 0x03, // ZSTD | MULTIPATH
            is_busy: false,
            contacts_only: false,
            enable_mdns: true,
            enable_udp_beacon: true,
            enable_sweep_fallback: false,
            sweep_timeout: Duration::from_secs(8),
        }
    }
}

/// Unified deduplicating peer table.
#[derive(Default)]
pub struct PeerTable {
    peers: HashMap<[u8; 16], DiscoveredPeer>,
}

impl PeerTable {
    /// Upserts a discovered peer, merging newly discovered addresses.
    /// Returns `(updated_peer, is_new)`.
    pub fn upsert(&mut self, incoming: DiscoveredPeer) -> (DiscoveredPeer, bool) {
        if let Some(existing) = self.peers.get_mut(&incoming.token) {
            // Merge addresses without duplicates
            for addr in incoming.addresses {
                if !existing.addresses.contains(&addr) {
                    existing.addresses.push(addr);
                }
            }
            if incoming.display_name.is_some() && existing.display_name.is_none() {
                existing.display_name = incoming.display_name;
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
            existing.cipher_caps |= incoming.cipher_caps;
            existing.feature_bits |= incoming.feature_bits;
            existing.is_busy = incoming.is_busy;
            existing.epoch = incoming.epoch;
            existing.last_seen = SystemTime::now();
            (existing.clone(), false)
        } else {
            self.peers.insert(incoming.token, incoming.clone());
            (incoming, true)
        }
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
    cancel_tx: Option<oneshot::Sender<()>>,
    mdns_daemon: Option<ServiceDaemon>,
}

impl DiscoveryEngine {
    /// Starts the multi-tiered discovery engine with the given configuration.
    pub async fn start(config: DiscoveryConfig) -> Result<Self, NetError> {
        let peer_table = Arc::new(RwLock::new(PeerTable::default()));
        let (event_tx, _) = broadcast::channel(128);
        let (cancel_tx, mut cancel_rx) = oneshot::channel();

        let mut mdns_daemon = None;

        // 1. T1 mDNS initialization
        if config.enable_mdns {
            match ServiceDaemon::new() {
                Ok(daemon) => {
                    let service_type = "_secureshare._tcp.local.";
                    let instance_name = format!(
                        "{:02x}{:02x}{:02x}{:02x}",
                        config.token[0], config.token[1], config.token[2], config.token[3]
                    );
                    let host_name = format!("{}.local.", instance_name);
                    let token_b32 = encode_base32(&config.token);

                    let c_val = format!("{:02x}", config.cipher_caps);
                    let f_val = format!("{:04x}", config.feature_bits);
                    let m_val = if config.is_busy { "1" } else { "0" };

                    let mut properties = vec![
                        ("v", "1"),
                        ("t", &token_b32),
                        ("c", &c_val),
                        ("f", &f_val),
                        ("m", m_val),
                    ];
                    let name_str = config.display_name.clone();
                    let class_str = config.device_class.clone();
                    if !config.contacts_only {
                        properties.push(("n", &name_str));
                    }
                    if !class_str.is_empty() {
                        properties.push(("d", &class_str));
                    }
                    properties.push(("o", std::env::consts::OS));

                    // Register mDNS service
                    let ifaces = scan_interfaces(&InterfaceFilterPolicy::default());
                    let local_ip = ifaces
                        .iter()
                        .flat_map(|i| i.ipv4.iter().map(|v| IpAddr::V4(v.addr)))
                        .next()
                        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));

                    match ServiceInfo::new(
                        service_type,
                        &instance_name,
                        &host_name,
                        local_ip,
                        config.tcp_port,
                        &properties[..],
                    ) {
                        Ok(svc_info) => {
                            let svc_info = svc_info.enable_addr_auto();
                            if let Err(e) = daemon.register(svc_info) {
                                warn!("Failed to register mDNS service: {}", e);
                            } else {
                                debug!("Registered mDNS service {}", instance_name);
                            }
                        }
                        Err(e) => warn!("Failed to create ServiceInfo: {}", e),
                    }

                    // Browse for mDNS services
                    match daemon.browse(service_type) {
                        Ok(receiver) => {
                            let table_clone = Arc::clone(&peer_table);
                            let tx_clone = event_tx.clone();
                            let own_token = config.token;

                            tokio::spawn(async move {
                                while let Ok(event) = receiver.recv_async().await {
                                    if let ServiceEvent::ServiceResolved(info) = event {
                                        trace!("mDNS resolved service: {}", info.get_fullname());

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

                                        let display_name =
                                            info.get_property_val_str("n").map(|s| s.to_string());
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
                                        let is_busy = info.get_property_val_str("m") == Some("1");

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
                                            epoch: 1,
                                            last_seen: SystemTime::now(),
                                        };

                                        let (updated, _) = table_clone.write().await.upsert(peer);
                                        let _ = tx_clone.send(updated);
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
            let config_clone = config.clone();

            tokio::spawn(async move {
                // Sender socket
                let send_socket = match UdpSocket::bind("0.0.0.0:0").await {
                    Ok(s) => {
                        let _ = s.set_broadcast(true);
                        Some(s)
                    }
                    Err(e) => {
                        warn!("Failed to bind UDP beacon transmitter socket: {}", e);
                        None
                    }
                };

                // Receiver socket on 53318 with reuse options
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
                        _ = &mut cancel_rx => {
                            debug!("UDP discovery engine stopping");
                            break;
                        }

                        // Periodic broadcast send
                        _ = beacon_interval.tick() => {
                            if let Some(ref sock) = send_socket {
                                let ifaces = scan_interfaces(&InterfaceFilterPolicy::default());
                                let bcast_addrs: Vec<Ipv4Addr> = ifaces
                                    .iter()
                                    .flat_map(|i| i.broadcast_addresses())
                                    .collect();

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
                                        config_clone.display_name.clone()
                                    },
                                };

                                if let Ok(encoded) = beacon.encode() {
                                    for bcast in bcast_addrs {
                                        let target = SocketAddr::new(IpAddr::V4(bcast), BEACON_UDP_PORT);
                                        let _ = sock.send_to(&encoded, target).await;
                                    }
                                    // Also send to limited broadcast
                                    let _ = sock.send_to(&encoded, SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), BEACON_UDP_PORT)).await;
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
                                        last_seen: SystemTime::now(),
                                        device_os: None,
                                    };

                                    let (updated, _) = table_clone.write().await.upsert(peer);
                                    let _ = tx_clone.send(updated);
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
            let sweep_port = config.tcp_port;
            let sweep_timeout = config.sweep_timeout;

            tokio::spawn(async move {
                tokio::time::sleep(sweep_timeout).await;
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
                            )
                            .await;
                        }
                    }
                }
            });
        }

        Ok(Self {
            config,
            peer_table,
            event_tx,
            cancel_tx: Some(cancel_tx),
            mdns_daemon,
        })
    }

    /// Subscribes to the unified stream of discovered peer events.
    pub fn subscribe(&self) -> broadcast::Receiver<DiscoveredPeer> {
        self.event_tx.subscribe()
    }

    /// Returns a reference to the discovery configuration.
    pub fn config(&self) -> &DiscoveryConfig {
        &self.config
    }

    /// Returns a current snapshot of all deduplicated peers in the peer table.
    pub async fn get_peers(&self) -> Vec<DiscoveredPeer> {
        self.peer_table.read().await.all_peers()
    }

    /// Stops the discovery engine and shuts down background tasks.
    pub fn shutdown(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
        if let Some(daemon) = self.mdns_daemon.take() {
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
                last_seen: SystemTime::now(),
                device_os: None,
            };

            let (updated, _) = table.write().await.upsert(peer);
            let _ = tx.send(updated);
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
        let addr1: SocketAddr = "192.168.1.10:53330".parse().unwrap();
        let addr2: SocketAddr = "192.168.2.10:53330".parse().unwrap();

        let p1 = DiscoveredPeer {
            token,
            display_name: Some("Alice".to_string()),
            device_class: None,
            addresses: vec![addr1],
            tcp_port: 53330,
            source: DiscoverySource::T2UdpBeacon,
            cipher_caps: 0x03,
            feature_bits: 0,
            is_busy: false,
            epoch: 1,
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
            tcp_port: 53330,
            source: DiscoverySource::T1Mdns,
            cipher_caps: 0x03,
            feature_bits: 0,
            is_busy: false,
            epoch: 1,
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
}
