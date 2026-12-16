// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-storage` — Normative storage engine, safe path sanitization, and sidecar journal for Peerbolt.
//!
//! Normative implementation of `docs/PLAN_V2.md` (§6.8, §6.9, §6.11, §7.1, §7.2, §7.6, §7.7, §7.8, §8.2, Appendix B.1, Appendix B.6):
//! - Path and filename sanitization against adversarial traversal, bidi overrides, and DOS device names.
//! - Positional file sinks and source readers with atomic renames and `cap-std` rooted isolation.
//! - Crash-consistent sidecar resume journal with CRC32C verification.
//! - Small-file pack lane chunking and streaming manifest page production.
//! - Positional byte-clamped reading with concurrent mutation detection.

#![deny(missing_docs)]

pub mod error;
pub mod journal;
pub mod sanitize;
pub mod scoped;
pub mod sink;
pub mod source;

// Re-exports for convenient top-level usage
pub use error::StorageError;
pub use journal::{
    compute_file_key, compute_pack_key, is_segment_complete, Journal, JournalRecord,
    JournalRecordType, JournalState, JOURNAL_RECORD_LEN,
};
pub use sanitize::{
    format_extended_win32_str, to_extended_win32_path, CollisionResolver, SafeRelativePath,
    TargetOsProfile,
};
pub use scoped::{
    active_scoped_storage_backend, clear_scoped_storage_backend, is_scoped_storage_root,
    is_scoped_storage_uri_str, open_storage_provider, register_scoped_storage_backend,
    ScopedOpenedSink, ScopedPartialEntry, ScopedStorageBackend, ScopedStorageProvider,
    CONTENT_URI_SCHEME_PREFIX, MEDIASTORE_SCHEME_PREFIX,
};
#[cfg(unix)]
pub use sink::RawFdFileSink;
pub use sink::{
    DurabilityMode, FileMetadataLite, FileSink, LocalDirStorageProvider, LocalFileSink,
    StorageProvider,
};
pub use source::{
    get_mtime_ns, is_ignored_filename, sanitize_virtual_filename, PackReadOutcome, SourceBacking,
    SourceInput, SourceReader, SourceScanResult, SourceScanner, DEFAULT_IGNORE_NAMES,
};
