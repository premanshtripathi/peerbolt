// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-testkit` — Test harness, fault injection streams, and corpus generators for Peerbolt.
//!
//! Normative implementation of `docs/PLAN_V2.md` (§11.1, §11.2):
//! - `fault_stream`: Fault-injecting asynchronous stream wrapper for drop, corruption, latency, and throttling simulations.
//! - `corpus`: Deterministic corpus generators for pack-lane and multi-segment benchmarks, and recursive BLAKE3 verification.

#![deny(missing_docs)]

pub mod corpus;
pub mod fault_stream;

pub use corpus::{
    generate_large_file, generate_small_file_tree, is_file_ignored, verify_directories_match,
    CorpusVerifyStats,
};
pub use fault_stream::{FaultConfig, FaultyProxy, FaultyStream};
