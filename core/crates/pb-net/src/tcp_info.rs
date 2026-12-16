// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Kernel `TCP_INFO` socket telemetry sampler for Linux & Android (#41c / B3).
//!
//! Uses a kernel-ABI-compatible `#[repr(C)]` prefix of `struct tcp_info` and
//! validates the `socklen_t` returned by `getsockopt(IPPROTO_TCP, TCP_INFO)` so
//! it works safely across Linux 4.x–6.x and Android Bionic API 26–36.

use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;

/// Aggregated kernel TCP socket telemetry for a transfer session (#41c / B3).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TcpSocketStats {
    /// Latest/average smoothed kernel RTT in microseconds.
    pub rtt_us: u32,
    /// Kernel RTT variance in microseconds.
    pub rtt_var_us: u32,
    /// Cumulative TCP retransmissions observed on the sampled data socket.
    pub total_retrans: u32,
    /// Peak sender congestion window in segments (`snd_cwnd`).
    pub snd_cwnd: u32,
    /// Peak kernel-estimated pacing/delivery rate in bits per second (0 if unavailable).
    pub delivery_rate_bps: u64,
    /// Number of 1 Hz samples collected during the transfer.
    pub samples: u32,
}

#[cfg(any(target_os = "linux", target_os = "android"))]
#[repr(C)]
#[derive(Default)]
struct LinuxTcpInfoPrefix {
    tcpi_state: u8,
    tcpi_ca_state: u8,
    tcpi_retransmits: u8,
    tcpi_probes: u8,
    tcpi_backoff: u8,
    tcpi_options: u8,
    tcpi_snd_wscale_rcv_wscale: u8,
    tcpi_delivery_rate_app_limited: u8,
    tcpi_rto: u32,
    tcpi_ato: u32,
    tcpi_snd_mss: u32,
    tcpi_rcv_mss: u32,
    tcpi_unacked: u32,
    tcpi_sacked: u32,
    tcpi_lost: u32,
    tcpi_retrans: u32,
    tcpi_fackets: u32,
    tcpi_last_data_sent: u32,
    tcpi_last_ack_sent: u32,
    tcpi_last_data_recv: u32,
    tcpi_last_ack_recv: u32,
    tcpi_pmtu: u32,
    tcpi_rcv_ssthresh: u32,
    tcpi_rtt: u32,
    tcpi_rttvar: u32,
    tcpi_snd_ssthresh: u32,
    tcpi_snd_cwnd: u32,
    tcpi_advmss: u32,
    tcpi_reordering: u32,
    tcpi_rcv_rtt: u32,
    tcpi_rcv_space: u32,
    tcpi_total_retrans: u32,
    tcpi_pacing_rate: u64,
    tcpi_max_pacing_rate: u64,
    tcpi_bytes_acked: u64,
    tcpi_bytes_received: u64,
    tcpi_segs_out: u32,
    tcpi_segs_in: u32,
    tcpi_notsent_bytes: u32,
    tcpi_min_rtt: u32,
    tcpi_data_segs_in: u32,
    tcpi_data_segs_out: u32,
    tcpi_delivery_rate: u64,
}

/// Samples kernel `TCP_INFO` from a raw socket file descriptor on Linux/Android.
#[cfg(any(target_os = "linux", target_os = "android"))]
#[allow(unsafe_code)]
#[must_use]
pub fn sample_tcp_info_fd(fd: std::os::fd::RawFd) -> Option<TcpSocketStats> {
    let mut info = LinuxTcpInfoPrefix::default();
    let mut len = std::mem::size_of::<LinuxTcpInfoPrefix>() as libc::socklen_t;
    // SAFETY: `info` is a valid, zero-initialized C-layout buffer of `len` bytes.
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::IPPROTO_TCP,
            libc::TCP_INFO,
            (&mut info as *mut LinuxTcpInfoPrefix).cast::<libc::c_void>(),
            &mut len,
        )
    };
    if rc != 0 {
        return None;
    }
    let min_core_len =
        std::mem::offset_of!(LinuxTcpInfoPrefix, tcpi_total_retrans) + std::mem::size_of::<u32>();
    if (len as usize) < min_core_len {
        return None;
    }
    let delivery_end =
        std::mem::offset_of!(LinuxTcpInfoPrefix, tcpi_delivery_rate) + std::mem::size_of::<u64>();
    let delivery_rate_bytes_s = if (len as usize) >= delivery_end && info.tcpi_delivery_rate > 0 {
        info.tcpi_delivery_rate
    } else if (len as usize)
        >= std::mem::offset_of!(LinuxTcpInfoPrefix, tcpi_pacing_rate) + std::mem::size_of::<u64>()
    {
        info.tcpi_pacing_rate
    } else {
        0
    };

    Some(TcpSocketStats {
        rtt_us: info.tcpi_rtt,
        rtt_var_us: info.tcpi_rttvar,
        total_retrans: info.tcpi_total_retrans,
        snd_cwnd: info.tcpi_snd_cwnd,
        delivery_rate_bps: delivery_rate_bytes_s.saturating_mul(8),
        samples: 1,
    })
}

/// Samples kernel `TCP_INFO` from a Tokio `TcpStream` (Linux/Android only; `None` on other OSes).
#[must_use]
pub fn sample_tcp_info(stream: &TcpStream) -> Option<TcpSocketStats> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use std::os::fd::AsRawFd;
        sample_tcp_info_fd(stream.as_raw_fd())
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        let _ = stream;
        None
    }
}

/// Duplicates a `TcpStream`'s underlying OS descriptor for non-intrusive 1 Hz `TCP_INFO` sampling.
#[cfg(any(target_os = "linux", target_os = "android"))]
#[must_use]
pub fn dup_tcp_fd(stream: &TcpStream) -> Option<std::os::fd::OwnedFd> {
    use std::os::fd::AsFd;
    stream.as_fd().try_clone_to_owned().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[tokio::test]
    async fn test_sample_tcp_info_on_loopback_socket() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let accept_task = tokio::spawn(async move { listener.accept().await.unwrap() });
        let client = TcpStream::connect(addr).await.unwrap();
        let (_server, _) = accept_task.await.unwrap();

        let stats = sample_tcp_info(&client).expect("TCP_INFO should succeed on Linux loopback");
        assert!(
            stats.snd_cwnd > 0,
            "expected positive snd_cwnd, got {stats:?}"
        );
        assert_eq!(stats.samples, 1);

        let dup = dup_tcp_fd(&client).expect("dup_tcp_fd should succeed");
        use std::os::fd::AsRawFd;
        let dup_stats = sample_tcp_info_fd(dup.as_raw_fd()).expect("dup fd TCP_INFO");
        assert!(dup_stats.snd_cwnd > 0);
    }
}
