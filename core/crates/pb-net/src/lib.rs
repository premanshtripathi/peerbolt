// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-net` — Interfaces, discovery, scoring, and connection racing for Peerbolt.
//!
//! Normative implementation of `docs/PLAN_V2.md` (§4.1–§4.8, Appendix A, Appendix B.1):
//! - Interface inventory, filtering, and watcher (`interfaces`).
//! - Link classification, priority scoring, and goodput estimation (`scoring`).
//! - Tiered discovery engine: T1 mDNS, T2 UDP broadcast, T3 sweep (`discovery`).
//! - Connection establishment via Happy Eyeballs v2 LAN racing and Hello exchange (`race`).

#![deny(missing_docs)]
#![deny(unsafe_code)]

pub mod discovery;
pub mod error;
pub mod interfaces;
pub mod race;
pub mod scoring;
pub mod tcp_info;

// Public re-exports for convenient top-level usage across Peerbolt crates.
pub use discovery::{
    decode_base32, encode_base32, DiscoveredPeer, DiscoveryConfig, DiscoveryEngine, DiscoveryEvent,
    DiscoverySource, PeerTable,
};
pub use error::NetError;
pub use interfaces::{
    calculate_broadcast, is_excluded_interface_name, is_ipv6_link_local, scan_interfaces,
    InterfaceFilterPolicy, InterfaceWatcher, Ipv4NetInfo, Ipv6NetInfo, NetworkInterface,
};
pub use race::{
    connect_race, connect_race_with_options, sort_candidates, CandidateAddr, ConnectedLink, Link,
    LinkMeta, RaceOptions,
};
pub use scoring::{classify_link, compute_est_bps, LinkClass};
