// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Pre-authentication DoS limiter and admission controller.
//!
//! Defined in `docs/SECURITY_MODEL.md`.
//! Enforces:
//! - Caps concurrent unauthenticated connections at 16 total and 2 per source key (/32 IPv4, /64 IPv6).
//! - Handshake rate limits: 20 per second globally and 3 per second per source key using monotonic `Instant` sliding windows.
//! - Session admission limits: at most 1 active incoming transfer session and up to 4 pending offers
//!   (additional incoming control sessions receive `WireErrorCode::Busy`).

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pb_proto::frame::WireErrorCode;
use thiserror::Error;

/// Maximum concurrent unauthenticated connections globally.
pub const MAX_CONCURRENT_UNAUTH_GLOBAL: usize = 16;

/// Maximum concurrent unauthenticated connections per source key.
pub const MAX_CONCURRENT_UNAUTH_PER_SOURCE: usize = 2;

/// Maximum handshake rate per second globally.
pub const MAX_RATE_GLOBAL_PER_SEC: usize = 20;

/// Maximum handshake rate per second per source key.
pub const MAX_RATE_PER_SOURCE_PER_SEC: usize = 3;

/// Maximum active incoming transfer sessions.
pub const MAX_ACTIVE_INCOMING_SESSIONS: usize = 1;

/// Maximum pending offers awaiting accept decision.
pub const MAX_PENDING_OFFERS: usize = 4;

/// Source address classification key for rate and concurrency limiting (§5.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKey {
    /// IPv4 /32 address.
    V4(Ipv4Addr),
    /// IPv6 /64 prefix (first 8 bytes).
    V6([u8; 8]),
}

impl SourceKey {
    /// Extracts the source key from an `IpAddr`.
    pub fn from_ip(ip: IpAddr) -> Self {
        match ip {
            IpAddr::V4(v4) => SourceKey::V4(v4),
            IpAddr::V6(v6) => {
                let mut prefix = [0u8; 8];
                prefix.copy_from_slice(&v6.octets()[0..8]);
                SourceKey::V6(prefix)
            }
        }
    }
}

/// Errors returned by `PreAuthLimiter`.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LimiterError {
    /// Global rate limit exceeded (20 handshakes/sec).
    #[error("Global handshake rate limit exceeded (max 20/s)")]
    GlobalRateLimitExceeded,

    /// Per-source rate limit exceeded (3 handshakes/sec).
    #[error("Source handshake rate limit exceeded (max 3/s)")]
    SourceRateLimitExceeded,

    /// Global concurrent unauthenticated connection limit exceeded (max 16).
    #[error("Global unauthenticated connection limit reached (max 16)")]
    GlobalConcurrentLimitExceeded,

    /// Per-source concurrent unauthenticated connection limit exceeded (max 2).
    #[error("Per-source unauthenticated connection limit reached (max 2)")]
    SourceConcurrentLimitExceeded,

    /// Incoming session admission limit exceeded.
    #[error("Session admission limit exceeded: {0:?}")]
    SessionAdmission(WireErrorCode),
}

#[derive(Debug)]
struct LimiterState {
    total_unauth: usize,
    per_source_unauth: HashMap<SourceKey, usize>,
    global_rate_window: VecDeque<Instant>,
    per_source_rate_windows: HashMap<SourceKey, VecDeque<Instant>>,
    active_incoming_sessions: usize,
    pending_offers: usize,
}

impl LimiterState {
    fn new() -> Self {
        Self {
            total_unauth: 0,
            per_source_unauth: HashMap::new(),
            global_rate_window: VecDeque::new(),
            per_source_rate_windows: HashMap::new(),
            active_incoming_sessions: 0,
            pending_offers: 0,
        }
    }

    fn prune_old_rates(&mut self, now: Instant) {
        let window = Duration::from_secs(1);
        let cutoff = now.checked_sub(window).unwrap_or(now);

        while let Some(&front) = self.global_rate_window.front() {
            if front < cutoff {
                self.global_rate_window.pop_front();
            } else {
                break;
            }
        }

        self.per_source_rate_windows.retain(|_, timestamps| {
            while let Some(&front) = timestamps.front() {
                if front < cutoff {
                    timestamps.pop_front();
                } else {
                    break;
                }
            }
            !timestamps.is_empty()
        });
    }
}

/// Thread-safe Pre-Authentication DoS Limiter and Admission Controller (§5.7).
#[derive(Clone)]
pub struct PreAuthLimiter {
    state: Arc<Mutex<LimiterState>>,
}

impl Default for PreAuthLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl PreAuthLimiter {
    /// Creates a new `PreAuthLimiter`.
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(LimiterState::new())),
        }
    }

    /// Attempts to acquire an unauthenticated connection slot for the given IP address.
    ///
    /// Checks:
    /// 1. Handshake rate limits (20/s globally, 3/s per source).
    /// 2. Concurrent unauthenticated connection caps (16 globally, 2 per source).
    ///
    /// Returns an RAII `PreAuthGuard` that decrements concurrent counts on drop.
    pub fn acquire_connection(&self, ip: IpAddr) -> Result<PreAuthGuard, LimiterError> {
        let mut state = self.state.lock().unwrap();
        let now = Instant::now();
        state.prune_old_rates(now);

        // 1. Check rate limits
        if state.global_rate_window.len() >= MAX_RATE_GLOBAL_PER_SEC {
            return Err(LimiterError::GlobalRateLimitExceeded);
        }

        let key = SourceKey::from_ip(ip);
        let source_window = state.per_source_rate_windows.entry(key).or_default();
        if source_window.len() >= MAX_RATE_PER_SOURCE_PER_SEC {
            return Err(LimiterError::SourceRateLimitExceeded);
        }

        // 2. Check concurrent connection caps
        if state.total_unauth >= MAX_CONCURRENT_UNAUTH_GLOBAL {
            return Err(LimiterError::GlobalConcurrentLimitExceeded);
        }

        let source_unauth = state.per_source_unauth.entry(key).or_insert(0);
        if *source_unauth >= MAX_CONCURRENT_UNAUTH_PER_SOURCE {
            return Err(LimiterError::SourceConcurrentLimitExceeded);
        }

        // Record entry
        state.global_rate_window.push_back(now);
        state
            .per_source_rate_windows
            .get_mut(&key)
            .unwrap()
            .push_back(now);

        state.total_unauth += 1;
        *state.per_source_unauth.get_mut(&key).unwrap() += 1;

        Ok(PreAuthGuard {
            state: Arc::clone(&self.state),
            key,
            active: true,
        })
    }

    /// Checks if a new incoming control session can be admitted.
    ///
    /// Per §5.7: at most 1 active incoming transfer session and up to 4 pending offers;
    /// additional incoming control sessions receive `WireErrorCode::Busy`.
    pub fn check_admission_capacity(&self) -> Result<(), WireErrorCode> {
        let state = self.state.lock().unwrap();
        if state.pending_offers >= MAX_PENDING_OFFERS {
            return Err(WireErrorCode::Busy);
        }
        Ok(())
    }

    /// Acquires a slot for a pending incoming offer (up to 4 pending offers).
    pub fn acquire_pending_offer(&self) -> Result<PendingOfferGuard, WireErrorCode> {
        let mut state = self.state.lock().unwrap();
        if state.pending_offers >= MAX_PENDING_OFFERS {
            return Err(WireErrorCode::Busy);
        }
        state.pending_offers += 1;
        Ok(PendingOfferGuard {
            state: Arc::clone(&self.state),
            active: true,
        })
    }

    /// Promotes a pending offer into an active transfer session (at most 1 active session).
    pub fn promote_to_active(
        &self,
        mut offer_guard: PendingOfferGuard,
    ) -> Result<ActiveSessionGuard, WireErrorCode> {
        let mut state = self.state.lock().unwrap();
        if state.active_incoming_sessions >= MAX_ACTIVE_INCOMING_SESSIONS {
            return Err(WireErrorCode::Busy);
        }
        // Consume the pending offer guard
        if offer_guard.active {
            state.pending_offers = state.pending_offers.saturating_sub(1);
            offer_guard.active = false;
        }
        state.active_incoming_sessions += 1;
        Ok(ActiveSessionGuard {
            state: Arc::clone(&self.state),
            active: true,
        })
    }

    /// Directly tries to acquire an active session slot (for auto-accepted transfers).
    pub fn acquire_active_session(&self) -> Result<ActiveSessionGuard, WireErrorCode> {
        let mut state = self.state.lock().unwrap();
        if state.active_incoming_sessions >= MAX_ACTIVE_INCOMING_SESSIONS {
            return Err(WireErrorCode::Busy);
        }
        state.active_incoming_sessions += 1;
        Ok(ActiveSessionGuard {
            state: Arc::clone(&self.state),
            active: true,
        })
    }

    /// Returns the current number of concurrent unauthenticated connections.
    pub fn total_unauth_count(&self) -> usize {
        self.state.lock().unwrap().total_unauth
    }

    /// Returns the unauthenticated count for a specific source IP.
    pub fn source_unauth_count(&self, ip: IpAddr) -> usize {
        let key = SourceKey::from_ip(ip);
        self.state
            .lock()
            .unwrap()
            .per_source_unauth
            .get(&key)
            .copied()
            .unwrap_or(0)
    }

    /// Returns the active incoming transfer session count.
    pub fn active_session_count(&self) -> usize {
        self.state.lock().unwrap().active_incoming_sessions
    }

    /// Returns the pending offer count.
    pub fn pending_offer_count(&self) -> usize {
        self.state.lock().unwrap().pending_offers
    }

    /// Returns a no-op guard for verified active-session `JoinData`/`RejoinControl` bursts (N1).
    pub(crate) fn bypass_guard(&self, ip: IpAddr) -> PreAuthGuard {
        PreAuthGuard {
            state: Arc::clone(&self.state),
            key: SourceKey::from_ip(ip),
            active: false,
        }
    }
}

/// RAII guard holding an unauthenticated connection slot.
/// Decrements global and per-source unauthenticated connection counts on drop.
#[derive(Debug)]
pub struct PreAuthGuard {
    state: Arc<Mutex<LimiterState>>,
    key: SourceKey,
    active: bool,
}

impl PreAuthGuard {
    /// Refunds the rate limit slot when the connection is confirmed as an auxiliary data connection
    /// belonging to an already authenticated session (§5.4, §5.7).
    pub fn mark_data_join(&self) {
        if !self.active {
            return;
        }
        let mut state = self.state.lock().unwrap();
        state.global_rate_window.pop_back();
        if let Some(source_window) = state.per_source_rate_windows.get_mut(&self.key) {
            source_window.pop_back();
        }
    }

    /// Defuses the guard when authentication succeeds, decrementing unauth counts early.
    pub fn defuse(mut self) {
        if self.active {
            let mut state = self.state.lock().unwrap();
            state.total_unauth = state.total_unauth.saturating_sub(1);
            if let Some(cnt) = state.per_source_unauth.get_mut(&self.key) {
                *cnt = cnt.saturating_sub(1);
                if *cnt == 0 {
                    state.per_source_unauth.remove(&self.key);
                }
            }
            self.active = false;
        }
    }
}

impl Drop for PreAuthGuard {
    fn drop(&mut self) {
        if self.active {
            let mut state = self.state.lock().unwrap();
            state.total_unauth = state.total_unauth.saturating_sub(1);
            if let Some(cnt) = state.per_source_unauth.get_mut(&self.key) {
                *cnt = cnt.saturating_sub(1);
                if *cnt == 0 {
                    state.per_source_unauth.remove(&self.key);
                }
            }
            self.active = false;
        }
    }
}

/// RAII guard holding a pending offer slot.
#[derive(Debug)]
pub struct PendingOfferGuard {
    state: Arc<Mutex<LimiterState>>,
    active: bool,
}

impl Drop for PendingOfferGuard {
    fn drop(&mut self) {
        if self.active {
            let mut state = self.state.lock().unwrap();
            state.pending_offers = state.pending_offers.saturating_sub(1);
            self.active = false;
        }
    }
}

/// RAII guard holding an active incoming transfer session slot.
#[derive(Debug)]
pub struct ActiveSessionGuard {
    state: Arc<Mutex<LimiterState>>,
    active: bool,
}

impl Drop for ActiveSessionGuard {
    fn drop(&mut self) {
        if self.active {
            let mut state = self.state.lock().unwrap();
            state.active_incoming_sessions = state.active_incoming_sessions.saturating_sub(1);
            self.active = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_concurrent_unauth_caps() {
        let limiter = PreAuthLimiter::new();
        let ip1: IpAddr = "192.168.1.10".parse().unwrap();
        let ip2: IpAddr = "192.168.1.11".parse().unwrap();

        let _g1 = limiter.acquire_connection(ip1).unwrap();
        let _g2 = limiter.acquire_connection(ip1).unwrap();
        // 3rd connection from same IP should fail
        assert_eq!(
            limiter.acquire_connection(ip1).unwrap_err(),
            LimiterError::SourceConcurrentLimitExceeded
        );

        // Different IP is permitted
        let _g3 = limiter.acquire_connection(ip2).unwrap();
        assert_eq!(limiter.total_unauth_count(), 3);
        assert_eq!(limiter.source_unauth_count(ip1), 2);
        assert_eq!(limiter.source_unauth_count(ip2), 1);

        drop(_g1);
        assert_eq!(limiter.source_unauth_count(ip1), 1);
        assert_eq!(limiter.total_unauth_count(), 2);

        // Now ip1 can acquire again
        let _g4 = limiter.acquire_connection(ip1).unwrap();
        assert_eq!(limiter.source_unauth_count(ip1), 2);
    }

    #[test]
    fn test_rate_limits() {
        let limiter = PreAuthLimiter::new();
        let ip: IpAddr = "10.0.0.1".parse().unwrap();

        let mut guards = Vec::new();
        // Source limit is 3 per second
        for _ in 0..3 {
            guards.push(limiter.acquire_connection(ip).unwrap());
            // drop guard immediately to avoid concurrent limit
            guards.pop();
        }

        // 4th handshake in same second from same IP hits source rate limit
        let res = limiter.acquire_connection(ip);
        assert_eq!(res.unwrap_err(), LimiterError::SourceRateLimitExceeded);
    }

    #[test]
    fn test_session_admission_limits() {
        let limiter = PreAuthLimiter::new();

        // Up to 4 pending offers
        let o1 = limiter.acquire_pending_offer().unwrap();
        let o2 = limiter.acquire_pending_offer().unwrap();
        let o3 = limiter.acquire_pending_offer().unwrap();
        let o4 = limiter.acquire_pending_offer().unwrap();
        assert_eq!(
            limiter.acquire_pending_offer().unwrap_err(),
            WireErrorCode::Busy
        );

        // Promote o1 to active
        let a1 = limiter.promote_to_active(o1).unwrap();
        assert_eq!(limiter.pending_offer_count(), 3);
        assert_eq!(limiter.active_session_count(), 1);

        // 2nd active session fails (max 1 active)
        assert_eq!(
            limiter.acquire_active_session().unwrap_err(),
            WireErrorCode::Busy
        );

        drop(a1);
        assert_eq!(limiter.active_session_count(), 0);

        // Now o2 can be promoted
        let _a2 = limiter.promote_to_active(o2).unwrap();
        assert_eq!(limiter.active_session_count(), 1);

        drop(o3);
        drop(o4);
        drop(_a2);
        assert_eq!(limiter.pending_offer_count(), 0);
        assert_eq!(limiter.active_session_count(), 0);
    }
}
