// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Connection racing and path selector (Happy Eyeballs v2 LAN).
//!
//! Defined in `docs/PLAN_V2.md` (§4.6, Appendix A, Appendix B.1).
//! Orders candidates by estimated goodput (`est_bps`), prioritizing IPv6 link-local addresses
//! on direct links, applies 50 ms staggers between attempts, tunes TCP options (`TCP_NODELAY`,
//! `SO_KEEPALIVE`, `TCP_USER_TIMEOUT`), and completes a 64-byte pre-handshake `Hello` exchange
//! before declaring a winning link.

use std::net::{IpAddr, SocketAddr, SocketAddrV6};
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tracing::{debug, trace};

use pb_proto::{negotiate, Hello, HelloIntent, NegotiatedParams, TransportRole, FEATURE_ZSTD};
use socket2::{Domain, Protocol, SockAddr, Socket, TcpKeepalive, Type};

use crate::error::NetError;
use crate::interfaces::is_ipv6_link_local;
use crate::scoring::LinkClass;

/// Appendix B.1 metadata describing a link.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LinkMeta {
    /// Physical link classification rank.
    pub class: LinkClass,
    /// Local interface index if known.
    pub local_if: Option<u32>,
    /// Link physical speed in bits per second if reported.
    pub speed_bps: Option<u64>,
    /// Measured round-trip time.
    pub rtt: Duration,
    /// Metered link flag (e.g. cellular or metered Wi-Fi).
    pub metered: bool,
}

/// Abstract connected byte stream trait per Appendix B.1.
pub trait Link: AsyncRead + AsyncWrite + Send + Unpin + 'static {
    /// Returns link metadata.
    fn meta(&self) -> &LinkMeta;
}

/// Candidate route address and scoring parameters for Happy Eyeballs racing (§4.6).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CandidateAddr {
    /// Local interface index.
    pub local_if_index: Option<u32>,
    /// Local interface OS name (e.g. `eth0`).
    pub local_if_name: Option<String>,
    /// Local IP address to bind before connecting.
    pub local_addr: Option<IpAddr>,
    /// Remote destination socket address.
    pub remote_addr: SocketAddr,
    /// Link classification of this candidate path.
    pub link_class: LinkClass,
    /// Estimated prior bandwidth in bits per second.
    pub est_bps: u64,
}

/// A connected, tuned, and Hello-verified TCP link.
pub struct ConnectedLink {
    /// Underlying tokio TCP stream.
    pub stream: TcpStream,
    /// Candidate route that won the race.
    pub candidate: CandidateAddr,
    /// Peer's pre-handshake Hello packet.
    pub peer_hello: Hello,
    /// Negotiated protocol parameters.
    pub negotiated: NegotiatedParams,
    /// Initial measured round-trip time during connection establishment.
    pub rtt: Duration,
    /// Link metadata.
    pub meta: LinkMeta,
}

impl AsyncRead for ConnectedLink {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for ConnectedLink {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

impl Link for ConnectedLink {
    fn meta(&self) -> &LinkMeta {
        &self.meta
    }
}

/// Optional tuning configuration for the connection race.
#[derive(Clone, Debug)]
pub struct RaceOptions {
    /// Custom dialer Hello to send (defaults to standard v1 dialer Hello).
    pub dialer_hello: Option<Hello>,
    /// Pre-handshake Hello exchange timeout (default 5 s per §4.6).
    pub hello_timeout: Duration,
    /// Stagger interval between candidate attempts (default 50 ms per §4.6).
    pub stagger_interval: Duration,
    /// Maximum stagger delay (default 400 ms per §4.6).
    pub max_stagger: Duration,
}

impl Default for RaceOptions {
    fn default() -> Self {
        Self {
            dialer_hello: None,
            hello_timeout: Duration::from_secs(5),
            stagger_interval: Duration::from_millis(50),
            max_stagger: Duration::from_millis(400),
        }
    }
}

/// Helper to test whether an address is an IPv6 link-local address.
fn is_candidate_link_local(remote: &SocketAddr) -> bool {
    match remote {
        SocketAddr::V6(v6) => is_ipv6_link_local(v6.ip()),
        _ => false,
    }
}

/// Sorts candidates according to Happy Eyeballs LAN rules (§4.6):
/// 1. Highest `est_bps` first.
/// 2. Prefer IPv6 link-local addresses (`fe80::` with scope ID) so direct links do not wait for DHCP/APIPA.
/// 3. Prefer lower rank number (Thunderbolt > 2.5 GbE > 1 GbE > USB > P2P > 5GHz Wi-Fi > 2.4GHz).
pub fn sort_candidates(candidates: &[CandidateAddr]) -> Vec<CandidateAddr> {
    let mut sorted = candidates.to_vec();
    sorted.sort_by(|a, b| {
        b.est_bps
            .cmp(&a.est_bps)
            .then_with(|| {
                let a_ll = is_candidate_link_local(&a.remote_addr);
                let b_ll = is_candidate_link_local(&b.remote_addr);
                b_ll.cmp(&a_ll)
            })
            .then_with(|| a.link_class.rank().cmp(&b.link_class.rank()))
    });
    sorted
}

/// Races candidate addresses using the staggered Happy Eyeballs algorithm (§4.6).
///
/// Implements 50 ms staggers between attempts, applies `socket2` TCP options, and
/// verifies the 64-byte pre-handshake `Hello` within a 5 s timeout.
/// The first candidate to successfully complete the `Hello` exchange wins;
/// all other connection attempts are immediately cancelled and dropped.
pub async fn connect_race(
    candidates: &[CandidateAddr],
    timeout: Duration,
) -> Result<ConnectedLink, NetError> {
    connect_race_with_options(candidates, timeout, RaceOptions::default()).await
}

/// Races candidate addresses with custom options.
pub async fn connect_race_with_options(
    candidates: &[CandidateAddr],
    timeout: Duration,
    options: RaceOptions,
) -> Result<ConnectedLink, NetError> {
    if candidates.is_empty() {
        return Err(NetError::AllCandidatesFailed);
    }

    let sorted = sort_candidates(candidates);
    let dialer_hello = options.dialer_hello.unwrap_or(Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: pb_crypto::local_cipher_caps(),
        feature_bits: FEATURE_ZSTD,
        intent: HelloIntent::Normal,
        sas_commit: [0u8; 32],
        hint: [0u8; 16],
    });

    let (win_tx, mut win_rx) = tokio::sync::mpsc::channel::<ConnectedLink>(1);
    let (fail_tx, mut fail_rx) = tokio::sync::mpsc::channel::<NetError>(sorted.len());

    let mut handles: Vec<JoinHandle<()>> = Vec::new();

    for (k, candidate) in sorted.into_iter().enumerate() {
        let win_tx = win_tx.clone();
        let fail_tx = fail_tx.clone();
        let hello_timeout = options.hello_timeout;
        let stagger = Duration::from_millis(
            (k as u64 * options.stagger_interval.as_millis() as u64)
                .min(options.max_stagger.as_millis() as u64),
        );

        let handle = tokio::spawn(async move {
            if !stagger.is_zero() {
                tokio::time::sleep(stagger).await;
            }

            match attempt_candidate(candidate, dialer_hello, hello_timeout).await {
                Ok(connected) => {
                    let _ = win_tx.send(connected).await;
                }
                Err(err) => {
                    trace!("Candidate attempt failed: {}", err);
                    let _ = fail_tx.send(err).await;
                }
            }
        });

        handles.push(handle);
    }

    // Drop original channel senders so channels close when tasks finish
    drop(win_tx);
    drop(fail_tx);

    let total_candidates = handles.len();
    let mut failed_count = 0;
    let mut version_err: Option<NetError> = None;

    let race_fut = async {
        loop {
            tokio::select! {
                Some(winner) = win_rx.recv() => {
                    return Ok(winner);
                }
                Some(err) = fail_rx.recv() => {
                    if matches!(err, NetError::Proto(pb_proto::ProtoError::NoCommonVersion { .. })) {
                        version_err = Some(err);
                    }
                    failed_count += 1;
                    if failed_count >= total_candidates {
                        return Err(version_err.unwrap_or(NetError::AllCandidatesFailed));
                    }
                }
                else => {
                    return Err(version_err.unwrap_or(NetError::AllCandidatesFailed));
                }
            }
        }
    };

    let result = match tokio::time::timeout(timeout, race_fut).await {
        Ok(res) => res,
        Err(_) => Err(NetError::RaceTimeout(timeout)),
    };

    // Immediately abort losing tasks
    for handle in handles {
        handle.abort();
    }

    result
}

/// Attempts a single TCP connection, tuning options and exchanging the pre-handshake Hello.
async fn attempt_candidate(
    candidate: CandidateAddr,
    dialer_hello: Hello,
    hello_timeout: Duration,
) -> Result<ConnectedLink, NetError> {
    // 1. Resolve scope ID for IPv6 link-local
    let mut effective_remote = candidate.remote_addr;
    if let SocketAddr::V6(ref v6) = effective_remote {
        if is_ipv6_link_local(v6.ip()) && v6.scope_id() == 0 {
            if let Some(scope_id) = candidate.local_if_index {
                effective_remote = SocketAddr::V6(SocketAddrV6::new(
                    *v6.ip(),
                    v6.port(),
                    v6.flowinfo(),
                    scope_id,
                ));
            }
        }
    }

    // 2. Create and tune socket using socket2
    let domain = match effective_remote {
        SocketAddr::V4(_) => Domain::IPV4,
        SocketAddr::V6(_) => Domain::IPV6,
    };

    let sock = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
    sock.set_nonblocking(true)?;
    sock.set_nodelay(true)?;

    // TCP keepalive: 5 s idle, 2 s interval, 3 probes (§4.6, Appendix A)
    let keepalive = TcpKeepalive::new()
        .with_time(Duration::from_secs(5))
        .with_interval(Duration::from_secs(2));
    #[cfg(not(target_os = "openbsd"))]
    #[cfg(not(target_os = "windows"))]
    let keepalive = keepalive.with_retries(3);
    sock.set_tcp_keepalive(&keepalive)?;

    // TCP_USER_TIMEOUT: 10 s on Linux / Android (§4.6, Appendix A)
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let _ = sock.set_tcp_user_timeout(Some(Duration::from_secs(10)));
    }

    // Explicit local address binding if specified
    if let Some(local_ip) = candidate.local_addr {
        let bind_addr = SocketAddr::new(local_ip, 0);
        sock.bind(&SockAddr::from(bind_addr))?;
    }

    // Interface device binding on supported platforms
    #[cfg(any(target_os = "android", target_os = "fuchsia", target_os = "linux"))]
    if let Some(ref if_name) = candidate.local_if_name {
        let _ = sock.bind_device(Some(if_name.as_bytes()));
    }

    // 3. Connect with timing
    let start_time = Instant::now();
    match sock.connect(&SockAddr::from(effective_remote)) {
        Ok(()) => {}
        Err(e) if is_in_progress(&e) => {}
        Err(e) => return Err(NetError::Io(e)),
    }

    let std_stream: std::net::TcpStream = sock.into();
    let mut tokio_stream = TcpStream::from_std(std_stream)?;

    // Wait for TCP handshake to complete (writable)
    tokio_stream.writable().await?;
    if let Some(err) = tokio_stream.take_error()? {
        return Err(NetError::Io(err));
    }

    let rtt = start_time.elapsed();

    // 4. Pre-handshake Hello exchange (§5.2) within hello_timeout
    let hello_exchange_fut = async {
        let encoded_dialer = dialer_hello.encode();
        tokio_stream.write_all(&encoded_dialer).await?;

        let mut buf = [0u8; pb_proto::HELLO_LEN];
        tokio_stream.read_exact(&mut buf).await?;

        let peer_hello = Hello::decode(&buf)?;
        let negotiated = negotiate(&dialer_hello, &peer_hello)?;
        Ok::<_, NetError>((peer_hello, negotiated))
    };

    let (peer_hello, negotiated) =
        match tokio::time::timeout(hello_timeout, hello_exchange_fut).await {
            Ok(res) => res?,
            Err(_) => return Err(NetError::HelloExchangeTimeout(hello_timeout)),
        };

    debug!(
        "Candidate {} won with RTT {:?}, negotiated version {}",
        effective_remote, rtt, negotiated.version
    );

    let meta = LinkMeta {
        class: candidate.link_class,
        local_if: candidate.local_if_index,
        speed_bps: Some(candidate.est_bps),
        rtt,
        metered: false,
    };

    Ok(ConnectedLink {
        stream: tokio_stream,
        candidate,
        peer_hello,
        negotiated,
        rtt,
        meta,
    })
}

/// Checks whether an OS error corresponds to a non-blocking in-progress connection.
fn is_in_progress(e: &std::io::Error) -> bool {
    if e.kind() == std::io::ErrorKind::WouldBlock {
        return true;
    }
    // Linux / Android EINPROGRESS = 115
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if e.raw_os_error() == Some(115) {
        return true;
    }
    // macOS / iOS / BSD EINPROGRESS = 36
    #[cfg(any(
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    if e.raw_os_error() == Some(36) {
        return true;
    }
    // Windows WSAEWOULDBLOCK = 10035
    #[cfg(windows)]
    if e.raw_os_error() == Some(10035) {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn test_candidate_sorting_prioritizes_speed_and_link_local() {
        let c_slow = CandidateAddr {
            local_if_index: Some(1),
            local_if_name: None,
            local_addr: None,
            remote_addr: "192.168.1.10:41330".parse().unwrap(),
            link_class: LinkClass::Wifi2_4GHzOrFastEthernet,
            est_bps: 10_000_000,
        };

        let c_fast = CandidateAddr {
            local_if_index: Some(2),
            local_if_name: None,
            local_addr: None,
            remote_addr: "192.168.1.11:41330".parse().unwrap(),
            link_class: LinkClass::WiredEthernet1G,
            est_bps: 940_000_000,
        };

        let c_link_local = CandidateAddr {
            local_if_index: Some(3),
            local_if_name: None,
            local_addr: None,
            remote_addr: "[fe80::1]:41330".parse().unwrap(),
            link_class: LinkClass::WiredEthernet1G,
            est_bps: 940_000_000,
        };

        let sorted = sort_candidates(&[c_slow.clone(), c_fast.clone(), c_link_local.clone()]);
        // Highest speed first; between equal speeds, link-local wins
        assert_eq!(sorted[0].remote_addr, c_link_local.remote_addr);
        assert_eq!(sorted[1].remote_addr, c_fast.remote_addr);
        assert_eq!(sorted[2].remote_addr, c_slow.remote_addr);
    }

    #[tokio::test]
    async fn test_connect_race_success() {
        // Spawn a mock listener responding to Hello
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let local_addr = listener.local_addr().unwrap();

        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; pb_proto::HELLO_LEN];
                if socket.read_exact(&mut buf).await.is_ok() {
                    let listener_hello = Hello {
                        proto_min: 1,
                        proto_max: 1,
                        role: TransportRole::Listener,
                        cipher_caps: pb_proto::CIPHER_AES_GCM_HW
                            | pb_proto::CIPHER_CHACHA20_POLY1305,
                        feature_bits: FEATURE_ZSTD,
                        intent: HelloIntent::Normal,
                        sas_commit: [0u8; 32],
                        hint: [0u8; 16],
                    };
                    let _ = socket.write_all(&listener_hello.encode()).await;
                }
            }
        });

        let candidate = CandidateAddr {
            local_if_index: None,
            local_if_name: None,
            local_addr: None,
            remote_addr: local_addr,
            link_class: LinkClass::WiredEthernet1G,
            est_bps: 940_000_000,
        };

        let res = connect_race(&[candidate], Duration::from_secs(3)).await;
        assert!(res.is_ok());
        let connected = res.unwrap();
        assert_eq!(connected.negotiated.version, 1);
        assert_eq!(connected.meta.class, LinkClass::WiredEthernet1G);
    }

    #[tokio::test]
    async fn test_connect_race_all_fail() {
        let dead_candidate = CandidateAddr {
            local_if_index: None,
            local_if_name: None,
            local_addr: None,
            remote_addr: "127.0.0.1:54321".parse().unwrap(),
            link_class: LinkClass::Wifi2_4GHzOrFastEthernet,
            est_bps: 10_000_000,
        };

        let res = connect_race(&[dead_candidate], Duration::from_millis(500)).await;
        assert!(res.is_err());
    }
}
