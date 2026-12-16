// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-ffi` — Thin FFI bridge, hot-restart-safe engine singleton,
//! and platform bridge adapters for Peerbolt.
//!
//! Normative implementation of `docs/PLAN_V2.md` (§3.2, §3.3, §3.6, §8.1, §8.2, §9.1–§9.5):
//! - `types`: FFI-safe flat data transfer objects without lifetimes or generic parameters.
//! - `loopback_bridge`: Apple AWDL / Wi-Fi Aware loopback bridge with 16-byte hijack token defense (§8.1).
//! - `android_bridge`: Android MediaStore raw file descriptor bridge adapters (§8.2).
//! - `api`: Idempotent hot-restart-safe engine facade, event/progress streams, and diagnostic exports (§9.1–§9.5).
//! - `c_api`: Zero-codegen C-ABI (`extern "C"`) exports for Dart `dart:ffi` integration.

#![deny(missing_docs)]

pub mod android_bridge;
#[cfg(target_os = "android")]
pub mod android_storage_bridge;
pub mod api;
pub mod c_api;
pub mod keywrap_bridge;
pub mod loopback_bridge;
pub mod types;

// Re-export top-level API and types for flutter_rust_bridge and test harnesses
pub use android_bridge::*;
pub use api::*;
pub use c_api::*;
pub use keywrap_bridge::*;
pub use loopback_bridge::*;
pub use types::*;
