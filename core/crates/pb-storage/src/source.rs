// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Source directory scanner, small-file packer, and positional reader per `docs/ARCHITECTURE.md`
//!
//! Scans local filesystem trees deterministically, classifies files into pack/segmented lanes,
//! bundles small files into bounded pack units, chunks entries into manifest pages,
//! and provides thread-safe positional reads with byte clamping and concurrent mutation detection.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pb_proto::limits::{
    MAX_MANIFEST_PAGE_ENTRIES, MAX_PACK_MEMBERS, PACK_HARD_CAP_LEN, PACK_TARGET_LEN,
    PACK_THRESHOLD_LEN, SEGMENT_LEN,
};
use pb_proto::messages::{Entry, EntryKind, Lane, ManifestPagePayload, OfferSummary, PackDesc};

use crate::error::StorageError;

/// Default filename patterns ignored during source scanning (§7.8).
pub const DEFAULT_IGNORE_NAMES: &[&str] = &[".DS_Store", "Thumbs.db", "desktop.ini"];

/// Checks whether a filename should be ignored by default (§7.8).
#[must_use]
pub fn is_ignored_filename(name: &str) -> bool {
    DEFAULT_IGNORE_NAMES.contains(&name) || name.starts_with("._")
}

/// Input source passed to [`SourceScanner::scan_inputs`] for zero-copy sending.
#[derive(Clone, Debug)]
pub enum SourceInput {
    /// Local filesystem file or directory path.
    Path(PathBuf),
    /// Owned seekable Unix/Android file descriptor (e.g., detached `content://` FD).
    #[cfg(unix)]
    RawFd {
        /// Owned file handle wrapped from `detachFd()`.
        file: Arc<File>,
        /// Suggested display filename from the provider.
        name: String,
        /// Optional fallback size if `fstat` reports 0.
        size_hint: u64,
        /// Optional modification time in nanoseconds since Unix epoch.
        mtime_ns: i64,
    },
    /// In-memory byte payload (e.g., Quick Text or clipboard screenshot) with zero disk writes.
    Memory {
        /// Suggested display filename.
        name: String,
        /// Shared immutable byte buffer.
        data: Arc<[u8]>,
        /// Modification time in nanoseconds since Unix epoch.
        mtime_ns: i64,
    },
}

/// Backing storage handle for a scanned manifest file entry.
#[derive(Clone, Debug)]
pub enum SourceBacking {
    /// Regular filesystem path read on demand.
    Path(PathBuf),
    /// Owned seekable Unix/Android file descriptor read via concurrent `pread`.
    #[cfg(unix)]
    RawFd(Arc<File>),
    /// Immutable in-memory byte slice.
    Memory(Arc<[u8]>),
}

/// Sanitizes an untrusted single-component filename (from `content://` or clipboard)
/// so it is always a valid single wire path component.
#[must_use]
pub fn sanitize_virtual_filename(raw: &str, fallback_prefix: &str) -> String {
    let trimmed = raw.trim();
    // Take only the last path segment if a provider accidentally passed a path
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or("").trim();

    let mut cleaned = String::with_capacity(base.len());
    for ch in base.chars() {
        if ch < ' ' || ch == '\u{7f}' || ch == '/' || ch == '\\' || ch == ':' {
            cleaned.push('_');
        } else {
            cleaned.push(ch);
        }
    }
    let cleaned = cleaned.trim().trim_matches('.');
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return format!("{fallback_prefix}.bin");
    }

    // Enforce 255-byte UTF-8 component limit while preserving extension if possible
    if cleaned.len() <= 255 {
        return cleaned.to_string();
    }
    let mut out = String::new();
    for ch in cleaned.chars() {
        if out.len() + ch.len_utf8() > 255 {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        format!("{fallback_prefix}.bin")
    } else {
        out
    }
}

fn deduplicate_root_name(candidate: String, used_lower: &mut HashSet<String>) -> String {
    if used_lower.insert(candidate.to_lowercase()) {
        return candidate;
    }
    let (stem, ext) = match candidate.rfind('.') {
        Some(idx) if idx > 0 && idx < candidate.len() - 1 => (&candidate[..idx], &candidate[idx..]),
        _ => (candidate.as_str(), ""),
    };
    for n in 1u32..=10_000 {
        let suffix = format!(" ({n}){ext}");
        let max_stem_bytes = 255usize.saturating_sub(suffix.len());
        let mut trunc_stem = String::new();
        for ch in stem.chars() {
            if trunc_stem.len() + ch.len_utf8() > max_stem_bytes {
                break;
            }
            trunc_stem.push(ch);
        }
        let next = format!("{trunc_stem}{suffix}");
        if used_lower.insert(next.to_lowercase()) {
            return next;
        }
    }
    candidate
}

/// Outcome of scanning one or more source paths or zero-copy virtual sources.
#[derive(Clone, Debug)]
pub struct SourceScanResult {
    /// Ordered list of manifest entries.
    pub entries: Vec<Entry>,
    /// Pack descriptors grouping files smaller than 1 MiB.
    pub packs: Vec<PackDesc>,
    /// Streaming manifest pages ready for transmission (§6.8).
    pub manifest_pages: Vec<ManifestPagePayload>,
    /// Offer summary for receiver confirmation UI (§6.7).
    pub summary: OfferSummary,
    /// Number of symlinks encountered and skipped (§7.8).
    pub skipped_symlinks: u64,
    /// Mapping from entry ID to source filesystem path (for path-backed entries).
    pub entry_paths: HashMap<u32, PathBuf>,
    /// Mapping from entry ID to unified source backing (Path, RawFd, or Memory).
    pub entry_sources: HashMap<u32, SourceBacking>,
}

/// Scanner that deterministically traverses directories and produces manifest pages and packs.
pub struct SourceScanner;

impl SourceScanner {
    /// Scans a slice of source files or directories rooted under their respective parents.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on unrecoverable filesystem failure.
    pub fn scan(source_paths: &[PathBuf]) -> Result<SourceScanResult, StorageError> {
        let inputs: Vec<SourceInput> = source_paths
            .iter()
            .cloned()
            .map(SourceInput::Path)
            .collect();
        Self::scan_inputs(&inputs)
    }

    /// Scans a heterogeneous slice of paths, owned Unix file descriptors, and in-memory blobs.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on unrecoverable filesystem or descriptor failure.
    pub fn scan_inputs(inputs: &[SourceInput]) -> Result<SourceScanResult, StorageError> {
        let mut entries = Vec::new();
        let mut entry_paths = HashMap::new();
        let mut entry_sources = HashMap::new();
        let mut skipped_symlinks = 0u64;
        let mut id_counter = 0u32;
        let mut root_names = Vec::new();
        let mut used_root_names: HashSet<String> = HashSet::new();

        for input in inputs {
            match input {
                SourceInput::Path(source_path) => {
                    if !source_path.exists() {
                        continue;
                    }

                    let raw_name = source_path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "root".to_string());
                    let file_name = deduplicate_root_name(raw_name, &mut used_root_names);

                    if root_names.len() < 64 && !root_names.contains(&file_name) {
                        root_names.push(file_name.clone());
                    }

                    let meta = std::fs::symlink_metadata(source_path)?;
                    if meta.file_type().is_symlink() {
                        skipped_symlinks = skipped_symlinks.saturating_add(1);
                        continue;
                    }

                    if meta.is_dir() {
                        Self::walk_dir(
                            source_path,
                            &file_name,
                            &mut entries,
                            &mut entry_paths,
                            &mut entry_sources,
                            &mut skipped_symlinks,
                            &mut id_counter,
                        )?;
                    } else if meta.is_file() {
                        let entry =
                            Self::build_file_entry(id_counter, file_name, source_path, &meta);
                        entry_paths.insert(id_counter, source_path.clone());
                        entry_sources.insert(id_counter, SourceBacking::Path(source_path.clone()));
                        entries.push(entry);
                        id_counter = id_counter.saturating_add(1);
                    }
                }
                #[cfg(unix)]
                SourceInput::RawFd {
                    file,
                    name,
                    size_hint,
                    mtime_ns,
                } => {
                    let meta = file.metadata()?;
                    let size = if meta.len() > 0 {
                        meta.len()
                    } else {
                        *size_hint
                    };
                    let effective_mtime = if *mtime_ns != 0 {
                        *mtime_ns
                    } else {
                        get_mtime_ns(&meta)
                    };
                    let safe_name = deduplicate_root_name(
                        sanitize_virtual_filename(name, "shared_file"),
                        &mut used_root_names,
                    );
                    if root_names.len() < 64 && !root_names.contains(&safe_name) {
                        root_names.push(safe_name.clone());
                    }
                    let lane = if size < PACK_THRESHOLD_LEN {
                        Lane::Pack
                    } else {
                        Lane::Segmented
                    };
                    let entry = Entry {
                        id: id_counter,
                        kind: EntryKind::File,
                        path: safe_name,
                        size,
                        mtime_ns: effective_mtime,
                        mode_flags: 0,
                        lane,
                    };
                    entry_sources.insert(id_counter, SourceBacking::RawFd(Arc::clone(file)));
                    entries.push(entry);
                    id_counter = id_counter.saturating_add(1);
                }
                SourceInput::Memory {
                    name,
                    data,
                    mtime_ns,
                } => {
                    let size = data.len() as u64;
                    let safe_name = deduplicate_root_name(
                        sanitize_virtual_filename(name, "clipboard_item"),
                        &mut used_root_names,
                    );
                    if root_names.len() < 64 && !root_names.contains(&safe_name) {
                        root_names.push(safe_name.clone());
                    }
                    let lane = if size < PACK_THRESHOLD_LEN {
                        Lane::Pack
                    } else {
                        Lane::Segmented
                    };
                    let entry = Entry {
                        id: id_counter,
                        kind: EntryKind::File,
                        path: safe_name,
                        size,
                        mtime_ns: *mtime_ns,
                        mode_flags: 0,
                        lane,
                    };
                    entry_sources.insert(id_counter, SourceBacking::Memory(Arc::clone(data)));
                    entries.push(entry);
                    id_counter = id_counter.saturating_add(1);
                }
            }
        }

        // Pack lane grouping (§6.9)
        let packs = Self::build_packs(&entries);

        // Chunk entries and packs into manifest pages (§6.8)
        let manifest_pages = Self::build_manifest_pages(&entries, &packs);

        // Build offer summary (§6.7)
        let mut files_est = 0u64;
        let mut dirs_est = 0u64;
        let mut bytes_est = 0u64;
        let mut has_executables_hint = false;

        for e in &entries {
            match e.kind {
                EntryKind::File => {
                    files_est = files_est.saturating_add(1);
                    bytes_est = bytes_est.saturating_add(e.size);
                    if e.is_executable() {
                        has_executables_hint = true;
                    }
                }
                EntryKind::Dir => {
                    dirs_est = dirs_est.saturating_add(1);
                }
            }
        }

        let summary = OfferSummary {
            root_names,
            files_est,
            dirs_est,
            bytes_est,
            estimate_final: true,
            has_executables_hint,
        };

        Ok(SourceScanResult {
            entries,
            packs,
            manifest_pages,
            summary,
            skipped_symlinks,
            entry_paths,
            entry_sources,
        })
    }

    /// Recursively walks a directory in deterministic sorted order (§6.8).
    fn walk_dir(
        dir_path: &Path,
        rel_prefix: &str,
        entries: &mut Vec<Entry>,
        entry_paths: &mut HashMap<u32, PathBuf>,
        entry_sources: &mut HashMap<u32, SourceBacking>,
        skipped_symlinks: &mut u64,
        id_counter: &mut u32,
    ) -> Result<(), StorageError> {
        let meta = std::fs::symlink_metadata(dir_path)?;

        // Emit parent directory entry before children (topological ordering)
        let dir_entry = Entry {
            id: *id_counter,
            kind: EntryKind::Dir,
            path: rel_prefix.to_string(),
            size: 0,
            mtime_ns: get_mtime_ns(&meta),
            mode_flags: 0,
            lane: Lane::Segmented,
        };
        entry_paths.insert(*id_counter, dir_path.to_path_buf());
        entry_sources.insert(*id_counter, SourceBacking::Path(dir_path.to_path_buf()));
        entries.push(dir_entry);
        *id_counter = id_counter.saturating_add(1);

        let mut read_entries = Vec::new();
        for item in std::fs::read_dir(dir_path)? {
            let item = item?;
            let name = item.file_name().to_string_lossy().to_string();
            if is_ignored_filename(&name) {
                continue;
            }
            read_entries.push((name, item.path()));
        }

        // Sort children deterministically by filename
        read_entries.sort_by(|a, b| a.0.cmp(&b.0));

        for (name, child_path) in read_entries {
            let child_meta = std::fs::symlink_metadata(&child_path)?;
            if child_meta.file_type().is_symlink() {
                *skipped_symlinks = skipped_symlinks.saturating_add(1);
                continue;
            }

            let child_rel = format!("{rel_prefix}/{name}");

            if child_meta.is_dir() {
                Self::walk_dir(
                    &child_path,
                    &child_rel,
                    entries,
                    entry_paths,
                    entry_sources,
                    skipped_symlinks,
                    id_counter,
                )?;
            } else if child_meta.is_file() {
                let file_entry =
                    Self::build_file_entry(*id_counter, child_rel, &child_path, &child_meta);
                entry_paths.insert(*id_counter, child_path.clone());
                entry_sources.insert(*id_counter, SourceBacking::Path(child_path));
                entries.push(file_entry);
                *id_counter = id_counter.saturating_add(1);
            }
        }

        Ok(())
    }

    /// Constructs an `Entry` for a file.
    fn build_file_entry(
        id: u32,
        rel_path: String,
        _path: &Path,
        meta: &std::fs::Metadata,
    ) -> Entry {
        let size = meta.len();
        let mtime_ns = get_mtime_ns(meta);

        #[cfg(unix)]
        let mode_flags = {
            use std::os::unix::fs::PermissionsExt;
            if (meta.permissions().mode() & 0o111) != 0 {
                Entry::MODE_EXECUTABLE
            } else {
                0u16
            }
        };
        #[cfg(not(unix))]
        let mode_flags = 0u16;

        let lane = if size < PACK_THRESHOLD_LEN {
            Lane::Pack
        } else {
            Lane::Segmented
        };

        Entry {
            id,
            kind: EntryKind::File,
            path: rel_path,
            size,
            mtime_ns,
            mode_flags,
            lane,
        }
    }

    /// Groups small files into PackDesc units per §6.9.
    fn build_packs(entries: &[Entry]) -> Vec<PackDesc> {
        let mut packs = Vec::new();
        let mut current_members = Vec::new();
        let mut current_bytes = 0u64;
        let mut pack_id = 0u32;

        for entry in entries {
            if entry.kind != EntryKind::File || entry.lane != Lane::Pack {
                continue;
            }

            let would_exceed_hard_cap =
                current_bytes.saturating_add(entry.size) > PACK_HARD_CAP_LEN;
            let reached_target = current_bytes >= PACK_TARGET_LEN;
            let reached_max_members = current_members.len() >= MAX_PACK_MEMBERS;

            if !current_members.is_empty()
                && (would_exceed_hard_cap || reached_target || reached_max_members)
            {
                packs.push(PackDesc {
                    pack_id,
                    members: current_members,
                    total_bytes: current_bytes,
                });
                pack_id = pack_id.saturating_add(1);
                current_members = Vec::new();
                current_bytes = 0;
            }

            current_members.push(entry.id);
            current_bytes = current_bytes.saturating_add(entry.size);
        }

        if !current_members.is_empty() {
            packs.push(PackDesc {
                pack_id,
                members: current_members,
                total_bytes: current_bytes,
            });
        }

        packs
    }

    /// Chunks entries and pack descriptors into streaming manifest pages (§6.8).
    fn build_manifest_pages(entries: &[Entry], packs: &[PackDesc]) -> Vec<ManifestPagePayload> {
        if entries.is_empty() {
            return vec![ManifestPagePayload {
                page_no: 0,
                entries: Vec::new(),
                packs: Vec::new(),
            }];
        }

        // Map pack_id to the maximum entry ID it contains
        let mut pack_max_entry: HashMap<u32, u32> = HashMap::new();
        for p in packs {
            if let Some(&max_id) = p.members.iter().max() {
                pack_max_entry.insert(p.pack_id, max_id);
            }
        }

        let mut pages = Vec::new();
        let mut page_no = 0u32;
        let mut emitted_packs = HashMap::new();

        for chunk in entries.chunks(MAX_MANIFEST_PAGE_ENTRIES) {
            let max_entry_in_page = chunk.iter().map(|e| e.id).max().unwrap_or(0);

            // Include packs whose members have all been emitted up to this page
            let mut page_packs = Vec::new();
            for p in packs {
                if emitted_packs.contains_key(&p.pack_id) {
                    continue;
                }
                if let Some(&max_id) = pack_max_entry.get(&p.pack_id) {
                    if max_id <= max_entry_in_page {
                        page_packs.push(p.clone());
                        emitted_packs.insert(p.pack_id, true);
                    }
                }
            }

            pages.push(ManifestPagePayload {
                page_no,
                entries: chunk.to_vec(),
                packs: page_packs,
            });
            page_no = page_no.saturating_add(1);
        }

        pages
    }
}

/// Result of reading a small-file pack (§6.9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackReadOutcome {
    /// ID of the pack.
    pub pack_id: u32,
    /// BLAKE3 checksum over the concatenated pack bytes.
    pub pack_hash: [u8; 32],
    /// Total bytes in the pack payload.
    pub total_bytes: usize,
    /// List of member entry IDs whose files were modified concurrently on disk.
    pub changed_entries: Vec<u32>,
}

/// Reader pool worker for reading segments and small-file packs with byte clamping (§7.1).
pub struct SourceReader {
    entries: HashMap<u32, Entry>,
    entry_sources: HashMap<u32, SourceBacking>,
    packs: HashMap<u32, PackDesc>,
}

impl SourceReader {
    /// Creates a new `SourceReader` initialized with the scan results.
    #[must_use]
    pub fn new(scan_result: &SourceScanResult) -> Self {
        let mut entries = HashMap::with_capacity(scan_result.entries.len());
        for e in &scan_result.entries {
            entries.insert(e.id, e.clone());
        }

        let mut packs = HashMap::with_capacity(scan_result.packs.len());
        for p in &scan_result.packs {
            packs.insert(p.pack_id, p.clone());
        }

        let mut entry_sources = scan_result.entry_sources.clone();
        for (id, path) in &scan_result.entry_paths {
            entry_sources
                .entry(*id)
                .or_insert_with(|| SourceBacking::Path(path.clone()));
        }

        Self {
            entries,
            entry_sources,
            packs,
        }
    }

    /// Reads an 8 MiB segment of a large file, computing its CV or BLAKE3 root (§6.10, §7.1).
    ///
    /// # Errors
    /// Returns `StorageError::SourceChanged` if the file length or modification time changed,
    /// or `StorageError::NotFound` if the entry is missing.
    pub fn read_segment(
        &self,
        entry_id: u32,
        seg_index: u64,
        buf: &mut Vec<u8>,
    ) -> Result<[u8; 32], StorageError> {
        let entry = self
            .entries
            .get(&entry_id)
            .ok_or_else(|| StorageError::NotFound(format!("entry {entry_id} not found")))?;
        let source = self.entry_sources.get(&entry_id).ok_or_else(|| {
            StorageError::NotFound(format!("source for entry {entry_id} not found"))
        })?;

        let offset = seg_index.saturating_mul(SEGMENT_LEN);
        if offset >= entry.size && entry.size > 0 {
            return Err(StorageError::Io(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "segment offset exceeds file size",
            )));
        }

        let seg_len = std::cmp::min(SEGMENT_LEN, entry.size.saturating_sub(offset)) as usize;
        buf.resize(seg_len, 0);

        match source {
            SourceBacking::Path(path) => {
                let meta = std::fs::metadata(path)?;
                if meta.len() != entry.size || get_mtime_ns(&meta) != entry.mtime_ns {
                    return Err(StorageError::SourceChanged(entry_id));
                }
                let file = File::open(path)?;
                Self::read_exact_positional(&file, offset, buf)?;
            }
            #[cfg(unix)]
            SourceBacking::RawFd(file) => {
                if let Ok(meta) = file.metadata() {
                    if meta.len() > 0 && meta.len() != entry.size {
                        return Err(StorageError::SourceChanged(entry_id));
                    }
                }
                Self::read_exact_positional(file, offset, buf)?;
            }
            SourceBacking::Memory(data) => {
                let start = offset as usize;
                let end = start.saturating_add(seg_len);
                if end > data.len() {
                    return Err(StorageError::SourceChanged(entry_id));
                }
                buf.copy_from_slice(&data[start..end]);
            }
        }

        let total_segments = if entry.size == 0 {
            0
        } else {
            entry.size.div_ceil(SEGMENT_LEN)
        };

        let hash = if entry.size == 0 {
            *blake3::hash(b"").as_bytes()
        } else if total_segments <= 1 {
            *blake3::hash(buf).as_bytes()
        } else {
            pb_crypto::hash::segment_cv(seg_index, buf)
        };

        Ok(hash)
    }

    fn read_exact_positional(file: &File, offset: u64, buf: &mut [u8]) -> Result<(), StorageError> {
        if buf.is_empty() {
            return Ok(());
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            file.read_exact_at(buf, offset)?;
            Ok(())
        }

        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            let mut read_bytes = 0;
            while read_bytes < buf.len() {
                let n = file.seek_read(
                    &mut buf[read_bytes..],
                    offset.saturating_add(read_bytes as u64),
                )?;
                if n == 0 {
                    return Err(StorageError::Io(std::io::ErrorKind::UnexpectedEof.into()));
                }
                read_bytes += n;
            }
            Ok(())
        }

        #[cfg(not(any(unix, windows)))]
        {
            use std::io::{Read, Seek, SeekFrom};
            let mut file_ref = file.try_clone()?;
            file_ref.seek(SeekFrom::Start(offset))?;
            file_ref.read_exact(buf)?;
            Ok(())
        }
    }

    /// Concatenates member file bytes for a pack in exact `members` order (§6.9).
    ///
    /// **Strict Byte-Clamping Rule:**
    /// For each member file, exactly `entry.size` bytes are read and appended to `buf`.
    /// If the file shrank or was deleted on disk, remainder is padded with `0x00`.
    /// If the file grew on disk, only the first `entry.size` bytes are read.
    /// Byte offsets for subsequent member files in the pack NEVER shift.
    /// Concurrent modifications are flagged in `PackReadOutcome.changed_entries`.
    ///
    /// # Errors
    /// Returns `StorageError::NotFound` if `pack_id` is unknown.
    pub fn read_pack(
        &self,
        pack_id: u32,
        buf: &mut Vec<u8>,
    ) -> Result<PackReadOutcome, StorageError> {
        let pack = self
            .packs
            .get(&pack_id)
            .ok_or_else(|| StorageError::NotFound(format!("pack {pack_id} not found")))?;

        buf.clear();
        buf.reserve(pack.total_bytes as usize);

        let mut changed_entries = Vec::new();

        for &member_id in &pack.members {
            let entry = self
                .entries
                .get(&member_id)
                .ok_or_else(|| StorageError::NotFound(format!("member {member_id} not found")))?;
            let source = self.entry_sources.get(&member_id).ok_or_else(|| {
                StorageError::NotFound(format!("source for member {member_id} not found"))
            })?;

            let target_len = entry.size as usize;
            let mut member_bytes = vec![0u8; target_len];

            let is_changed = match source {
                SourceBacking::Path(path) => match std::fs::metadata(path) {
                    Ok(meta) => {
                        let mut changed =
                            meta.len() != entry.size || get_mtime_ns(&meta) != entry.mtime_ns;
                        match File::open(path) {
                            Ok(mut file) => {
                                use std::io::Read;
                                let mut read_total = 0;
                                while read_total < target_len {
                                    match file.read(&mut member_bytes[read_total..]) {
                                        Ok(0) => {
                                            changed = true;
                                            break; // EOF reached early
                                        }
                                        Ok(n) => read_total += n,
                                        Err(_) => {
                                            changed = true;
                                            break;
                                        }
                                    }
                                }
                            }
                            Err(_) => changed = true,
                        }
                        changed
                    }
                    Err(_) => true, // File missing or unreadable
                },
                #[cfg(unix)]
                SourceBacking::RawFd(file) => {
                    use std::os::unix::fs::FileExt;
                    let mut changed = false;
                    if let Ok(meta) = file.metadata() {
                        if meta.len() > 0 && meta.len() != entry.size {
                            changed = true;
                        }
                    }
                    let mut read_total = 0usize;
                    while read_total < target_len {
                        match file.read_at(&mut member_bytes[read_total..], read_total as u64) {
                            Ok(0) => {
                                changed = true;
                                break;
                            }
                            Ok(n) => read_total += n,
                            Err(_) => {
                                changed = true;
                                break;
                            }
                        }
                    }
                    changed
                }
                SourceBacking::Memory(data) => {
                    let copy_len = std::cmp::min(target_len, data.len());
                    member_bytes[..copy_len].copy_from_slice(&data[..copy_len]);
                    data.len() != target_len
                }
            };

            if is_changed {
                changed_entries.push(entry.id);
            }

            // Append clamped bytes (exactly target_len bytes)
            buf.extend_from_slice(&member_bytes);
        }

        let pack_hash = *blake3::hash(buf).as_bytes();

        Ok(PackReadOutcome {
            pack_id,
            pack_hash,
            total_bytes: buf.len(),
            changed_entries,
        })
    }
}

/// Computes file modification time in nanoseconds since the Unix epoch.
#[must_use]
pub fn get_mtime_ns(meta: &std::fs::Metadata) -> i64 {
    if let Ok(modified) = meta.modified() {
        match modified.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_nanos() as i64,
            Err(e) => -(e.duration().as_nanos() as i64),
        }
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_ignored_filename() {
        assert!(is_ignored_filename(".DS_Store"));
        assert!(is_ignored_filename("Thumbs.db"));
        assert!(is_ignored_filename("desktop.ini"));
        assert!(is_ignored_filename("._my_apple_double"));
        assert!(!is_ignored_filename("regular_file.txt"));
        assert!(!is_ignored_filename("image.png"));
    }

    #[test]
    fn test_pack_closing_rule_at_8_mib_and_12_mib() {
        // Test pack closing rules:
        // Create 15 files of 900 KiB each (< 1 MiB -> Lane::Pack)
        let entries: Vec<Entry> = (0..15)
            .map(|id| Entry {
                id,
                kind: EntryKind::File,
                path: format!("file_{id}.bin"),
                size: 900 * 1024,
                mtime_ns: 0,
                mode_flags: 0,
                lane: Lane::Pack,
            })
            .collect();

        let packs = SourceScanner::build_packs(&entries);
        // Pack 0 closes when target length (8 MiB) is reached, spilling remaining files to pack 1
        assert!(packs.len() >= 2);
        for p in &packs {
            assert!(p.total_bytes <= PACK_HARD_CAP_LEN);
        }
    }
}
