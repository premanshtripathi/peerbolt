//! Unified error types for `ss-net`.

use std::net::IpAddr;
use std::time::Duration;
use thiserror::Error;

use ss_crypto::CryptoError;
use ss_proto::ProtoError;

/// Unified networking error type for SecureShare.
#[derive(Debug, Error)]
pub enum NetError {
    /// Underlying I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Protocol encoding/decoding/validation error.
    #[error("Protocol error: {0}")]
    Proto(#[from] ProtoError),

    /// Cryptographic operation error.
    #[error("Crypto error: {0}")]
    Crypto(#[from] CryptoError),

    /// mDNS discovery or registration error.
    #[error("mDNS error: {0}")]
    Mdns(String),

    /// All candidate connections in Happy Eyeballs race failed.
    #[error("All candidate connections failed")]
    AllCandidatesFailed,

    /// Connection race timed out before any candidate succeeded.
    #[error("Connection race timed out after {0:?}")]
    RaceTimeout(Duration),

    /// Pre-handshake Hello exchange timed out.
    #[error("Hello exchange timed out after {0:?}")]
    HelloExchangeTimeout(Duration),

    /// Hello negotiation failed with peer.
    #[error("Negotiation failed: {0}")]
    NegotiationFailed(String),

    /// Beacon rate limit exceeded for a specific source IP.
    #[error("Beacon rate limit exceeded for {0}")]
    RateLimitExceeded(IpAddr),

    /// Malformed or unexpected beacon packet received.
    #[error("Invalid beacon: {0}")]
    InvalidBeacon(String),

    /// Interface not found on system.
    #[error("Interface not found: {0}")]
    InterfaceNotFound(String),

    /// Operation was cancelled or engine was shut down.
    #[error("Operation cancelled")]
    Cancelled,
}
