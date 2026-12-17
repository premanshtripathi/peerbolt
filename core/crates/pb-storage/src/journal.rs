// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Sidecar resume journal per `docs/PROTOCOL.md`
//!
//! Provides durable crash-resilient tracking of completed transfer units (segments,
//! files, packs) using an append-only binary journal with CRC32C checksums.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use pb_proto::limits::SEGMENT_LEN;

use crate::error::StorageError;

/// Magic bytes identifying a versioned Peerbolt sidecar journal header (N4).
pub const JOURNAL_MAGIC: [u8; 4] = *b"PBJ1";

/// Current sidecar journal binary header version.
pub const JOURNAL_FORMAT_VERSION: u16 = 1;

/// Length of the versioned journal header in bytes (`magic[4] || version[2] || reserved[2]`).
pub const JOURNAL_HEADER_LEN: usize = 8;

/// Binary length of a single journal record in bytes.
pub const JOURNAL_RECORD_LEN: usize = 57;

#[inline]
fn encode_journal_header() -> [u8; JOURNAL_HEADER_LEN] {
    let mut hdr = [0u8; JOURNAL_HEADER_LEN];
    hdr[..4].copy_from_slice(&JOURNAL_MAGIC);
    hdr[4..6].copy_from_slice(&JOURNAL_FORMAT_VERSION.to_be_bytes());
    hdr
}

/// Record type marker in the binary journal (§6.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum JournalRecordType {
    /// 8 MiB segment completed and durable on disk (hash = 32B CV).
    SegDone = 1,
    /// Complete file verified and finalized (hash = 32B BLAKE3 root).
    FileDone = 2,
    /// Small-file pack verified and finalized (hash = 32B pack BLAKE3 hash).
    PackDone = 3,
    /// File transfer aborted.
    FileAbort = 4,
}

impl TryFrom<u8> for JournalRecordType {
    type Error = StorageError;

    fn try_from(val: u8) -> Result<Self, Self::Error> {
        match val {
            1 => Ok(Self::SegDone),
            2 => Ok(Self::FileDone),
            3 => Ok(Self::PackDone),
            4 => Ok(Self::FileAbort),
            other => Err(StorageError::InvalidJournalRecord(format!(
                "unknown journal record type: {other}"
            ))),
        }
    }
}

/// Fixed 57-byte binary record appended to the sidecar journal (§6.11).
///
/// Layout:
/// - `record_type`: `u8` (byte 0)
/// - `key`: `16 B` (bytes 1..17)
/// - `seg_index`: `u32` big-endian (bytes 17..21)
/// - `hash`: `32 B` (bytes 21..53)
/// - `crc32c`: `u32` big-endian (bytes 53..57, computed over bytes 0..53)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JournalRecord {
    /// Type of completed operation.
    pub record_type: JournalRecordType,
    /// 16-byte content-derived file key or pack key.
    pub key: [u8; 16],
    /// Segment index (0 for single-segment/pack/file records).
    pub seg_index: u32,
    /// 32-byte cryptographic hash (segment CV, file root, or pack hash).
    pub hash: [u8; 32],
}

impl JournalRecord {
    /// Encodes the record into the normative 57-byte wire format with CRC32C.
    #[must_use]
    pub fn encode(&self) -> [u8; JOURNAL_RECORD_LEN] {
        let mut buf = [0u8; JOURNAL_RECORD_LEN];
        buf[0] = self.record_type as u8;
        buf[1..17].copy_from_slice(&self.key);
        buf[17..21].copy_from_slice(&self.seg_index.to_be_bytes());
        buf[21..53].copy_from_slice(&self.hash);

        let crc = crc32c::crc32c(&buf[..53]);
        buf[53..57].copy_from_slice(&crc.to_be_bytes());
        buf
    }

    /// Decodes a record from a 57-byte buffer, verifying the trailing CRC32C checksum.
    ///
    /// # Errors
    /// Returns `StorageError::CrcMismatch` if the checksum does not match, or
    /// `StorageError::InvalidJournalRecord` if the record type is unknown.
    pub fn decode(buf: &[u8; JOURNAL_RECORD_LEN]) -> Result<Self, StorageError> {
        let expected_crc = u32::from_be_bytes(buf[53..57].try_into().unwrap());
        let computed_crc = crc32c::crc32c(&buf[..53]);
        if expected_crc != computed_crc {
            return Err(StorageError::CrcMismatch {
                expected: expected_crc,
                found: computed_crc,
            });
        }

        let record_type = JournalRecordType::try_from(buf[0])?;
        let mut key = [0u8; 16];
        key.copy_from_slice(&buf[1..17]);
        let seg_index = u32::from_be_bytes(buf[17..21].try_into().unwrap());
        let mut hash = [0u8; 32];
        hash.copy_from_slice(&buf[21..53]);

        Ok(Self {
            record_type,
            key,
            seg_index,
            hash,
        })
    }
}

/// Computes the persistent 16-byte file key (§6.11).
///
/// Derived from the first 16 bytes of:
/// `BLAKE3(sender_peer_id || normalized_wire_path || size || mtime_ns)`
#[must_use]
pub fn compute_file_key(
    sender_peer_id: &[u8; 16],
    normalized_wire_path: &str,
    size: u64,
    mtime_ns: i64,
) -> [u8; 16] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(sender_peer_id);
    hasher.update(normalized_wire_path.as_bytes());
    hasher.update(&size.to_be_bytes());
    hasher.update(&mtime_ns.to_be_bytes());

    let mut out = [0u8; 16];
    out.copy_from_slice(&hasher.finalize().as_bytes()[..16]);
    out
}

/// Computes the persistent 16-byte pack key (§6.11).
///
/// Derived from the first 16 bytes of:
/// `BLAKE3(member_file_keys[0] || member_file_keys[1] || ...)`
#[must_use]
pub fn compute_pack_key(member_file_keys: &[[u8; 16]]) -> [u8; 16] {
    let mut hasher = blake3::Hasher::new();
    for k in member_file_keys {
        hasher.update(k);
    }

    let mut out = [0u8; 16];
    out.copy_from_slice(&hasher.finalize().as_bytes()[..16]);
    out
}

/// Reconstructed state from replaying the sidecar journal (§6.11).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JournalState {
    /// Completed segments per file key: `seg_index -> 32B CV`.
    pub completed_segments: HashMap<[u8; 16], BTreeMap<u32, [u8; 32]>>,
    /// Completed and finalized files.
    pub completed_files: HashSet<[u8; 16]>,
    /// Completed and finalized packs.
    pub completed_packs: HashSet<[u8; 16]>,
    /// Explicitly aborted files.
    pub aborted_files: HashSet<[u8; 16]>,
}

/// Sidecar journal manager for crash-consistent transfer resumption (§6.11).
pub struct Journal {
    file: File,
    path: PathBuf,
    state: JournalState,
}

impl Journal {
    /// Detects the on-disk journal format version (`0` = legacy headerless v0, `>= 1` = `PBJ1` header).
    ///
    /// # Errors
    /// Returns `StorageError::Io` if the file cannot be read.
    pub fn detect_format_version(path: &Path) -> Result<u16, StorageError> {
        let mut f = File::open(path)?;
        let mut buf = [0u8; JOURNAL_HEADER_LEN];
        let mut read = 0usize;
        while read < JOURNAL_HEADER_LEN {
            let n = f.read(&mut buf[read..])?;
            if n == 0 {
                break;
            }
            read += n;
        }
        if read >= JOURNAL_HEADER_LEN && buf[..4] == JOURNAL_MAGIC {
            Ok(u16::from_be_bytes([buf[4], buf[5]]))
        } else {
            Ok(0)
        }
    }

    /// Opens or creates the sidecar journal at `path`. Replays existing records
    /// to reconstruct state and truncates torn writes if found.
    ///
    /// Newly created (or empty) journals carry the 8-byte `PBJ1` v1 header; existing
    /// legacy headerless v0 journals remain readable and appendable seamlessly.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on filesystem failure or `StorageError::UnsupportedJournalVersion`
    /// if the file carries a newer unrecognized header version.
    pub fn open_or_create(path: &Path) -> Result<Self, StorageError> {
        let state = if path.exists() {
            Self::replay(path)?
        } else {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            JournalState::default()
        };

        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;

        if file.metadata()?.len() == 0 {
            let hdr = encode_journal_header();
            file.write_all(&hdr)?;
            file.flush()?;
        }

        Ok(Self {
            file,
            path: path.to_path_buf(),
            state,
        })
    }

    /// Current reconstructed journal state.
    #[must_use]
    pub fn state(&self) -> &JournalState {
        &self.state
    }

    /// Path to this journal file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Flushes journal file contents to durable storage.
    pub fn sync_data(&self) -> Result<(), StorageError> {
        self.file.sync_data()?;
        Ok(())
    }

    /// Appends a batch of records to the journal and conditionally syncs (Durability Invariant J1).
    ///
    /// # Errors
    /// Returns `StorageError::Io` on disk write failure.
    pub fn append_batch(
        &mut self,
        records: &[JournalRecord],
        sync: bool,
    ) -> Result<(), StorageError> {
        self.file.seek(SeekFrom::End(0))?;

        for record in records {
            let encoded = record.encode();
            self.file.write_all(&encoded)?;

            // Update in-memory state
            match record.record_type {
                JournalRecordType::SegDone => {
                    self.state.completed_files.remove(&record.key);
                    self.state.aborted_files.remove(&record.key);
                    self.state
                        .completed_segments
                        .entry(record.key)
                        .or_default()
                        .insert(record.seg_index, record.hash);
                }
                JournalRecordType::FileDone => {
                    self.state.completed_files.insert(record.key);
                    self.state.completed_segments.remove(&record.key);
                    self.state.aborted_files.remove(&record.key);
                }
                JournalRecordType::PackDone => {
                    self.state.completed_packs.insert(record.key);
                }
                JournalRecordType::FileAbort => {
                    self.state.aborted_files.insert(record.key);
                    self.state.completed_segments.remove(&record.key);
                }
            }
        }

        if sync {
            self.file.sync_data()?;
        }

        Ok(())
    }

    /// Replays a journal file from start to finish, cleanly recovering from power loss / torn tails (§6.11).
    ///
    /// Reads both versioned v1 (`PBJ1` 8-byte header) and legacy headerless v0 journals.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on file access failure, or `StorageError::UnsupportedJournalVersion`
    /// if the header specifies an unrecognized future format version.
    pub fn replay(path: &Path) -> Result<JournalState, StorageError> {
        let mut file = OpenOptions::new().read(true).write(true).open(path)?;

        let file_len = file.metadata()?.len();
        if file_len == 0 {
            return Ok(JournalState::default());
        }

        let mut state = JournalState::default();
        let mut valid_bytes = 0u64;

        // Inspect optional 8-byte v1 header (`PBJ1 || u16 BE version || [0, 0]`).
        // Legacy v0 records always begin with record_type in 1..=4, never ASCII 'P' (0x50).
        let mut prefix = [0u8; JOURNAL_HEADER_LEN];
        let mut prefix_read = 0usize;
        while prefix_read < JOURNAL_HEADER_LEN {
            let n = file.read(&mut prefix[prefix_read..])?;
            if n == 0 {
                break;
            }
            prefix_read += n;
        }

        if prefix_read >= 4 && prefix[..4] == JOURNAL_MAGIC {
            if prefix_read < JOURNAL_HEADER_LEN {
                // Torn header write during crash before first record: truncate to empty.
                let _ = file.set_len(0);
                return Ok(state);
            }
            let version = u16::from_be_bytes([prefix[4], prefix[5]]);
            if version != JOURNAL_FORMAT_VERSION {
                return Err(StorageError::UnsupportedJournalVersion(version));
            }
            if prefix[6] != 0 || prefix[7] != 0 {
                return Err(StorageError::InvalidJournalRecord(
                    "non-zero reserved bytes in journal header".into(),
                ));
            }
            valid_bytes = JOURNAL_HEADER_LEN as u64;
        } else {
            // Legacy v0 headerless journal: rewind to offset 0.
            file.seek(SeekFrom::Start(0))?;
        }

        let mut record_buf = [0u8; JOURNAL_RECORD_LEN];

        loop {
            match file.read_exact(&mut record_buf) {
                Ok(()) => {
                    match JournalRecord::decode(&record_buf) {
                        Ok(record) => {
                            valid_bytes = valid_bytes.saturating_add(JOURNAL_RECORD_LEN as u64);
                            match record.record_type {
                                JournalRecordType::SegDone => {
                                    state.completed_files.remove(&record.key);
                                    state.aborted_files.remove(&record.key);
                                    state
                                        .completed_segments
                                        .entry(record.key)
                                        .or_default()
                                        .insert(record.seg_index, record.hash);
                                }
                                JournalRecordType::FileDone => {
                                    state.completed_files.insert(record.key);
                                    state.completed_segments.remove(&record.key);
                                }
                                JournalRecordType::PackDone => {
                                    state.completed_packs.insert(record.key);
                                }
                                JournalRecordType::FileAbort => {
                                    state.aborted_files.insert(record.key);
                                    state.completed_segments.remove(&record.key);
                                }
                            }
                        }
                        Err(_) => {
                            // CRC mismatch or invalid record type (torn write during power loss).
                            // Truncate to the end of the last known good record.
                            let _ = file.set_len(valid_bytes);
                            break;
                        }
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => {
                    // Clean end or trailing partial record (< 57 bytes).
                    let _ = file.set_len(valid_bytes);
                    break;
                }
                Err(err) => return Err(StorageError::Io(err)),
            }
        }

        Ok(state)
    }

    /// Verifies the completed segments for a file against the `.part` file on disk (§6.11 Step 3).
    ///
    /// Re-reads and re-hashes the **last completed segment** recorded in the journal.
    /// - If it matches, returns the compact bitfield of completed segments.
    /// - If it mismatches, drops the last completed segment and the segment immediately
    ///   preceding it, and returns the pruned bitfield (or `None` if no segments remain).
    ///
    /// # Errors
    /// Returns `StorageError::Io` on disk read failure.
    pub fn verify_resume_bitmap(
        &self,
        file_key: &[u8; 16],
        part_file: &File,
        expected_file_size: u64,
    ) -> Result<Option<Vec<u8>>, StorageError> {
        let meta = part_file.metadata()?;
        if meta.len() != expected_file_size {
            return Ok(None);
        }

        let seg_map = match self.state.completed_segments.get(file_key) {
            Some(m) if !m.is_empty() => m,
            _ => return Ok(None),
        };

        let total_segments = if expected_file_size == 0 {
            0
        } else {
            expected_file_size.div_ceil(SEGMENT_LEN)
        };

        // Last completed segment recorded
        let (&last_seg_idx, &expected_hash) = seg_map.iter().next_back().unwrap();

        let offset = (last_seg_idx as u64).saturating_mul(SEGMENT_LEN);
        if offset >= expected_file_size {
            return Ok(None);
        }

        let seg_len = std::cmp::min(SEGMENT_LEN, expected_file_size - offset) as usize;
        let mut buf = vec![0u8; seg_len];

        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            let mut read_bytes = 0;
            while read_bytes < seg_len {
                let n = part_file.read_at(
                    &mut buf[read_bytes..],
                    offset.saturating_add(read_bytes as u64),
                )?;
                if n == 0 {
                    return Ok(None);
                }
                read_bytes += n;
            }
        }

        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            let mut read_bytes = 0;
            while read_bytes < seg_len {
                let n = part_file.seek_read(
                    &mut buf[read_bytes..],
                    offset.saturating_add(read_bytes as u64),
                )?;
                if n == 0 {
                    return Ok(None);
                }
                read_bytes += n;
            }
        }

        #[cfg(not(any(unix, windows)))]
        {
            // Portable fallback: seek and read
            let mut file_ref = part_file;
            file_ref.seek(SeekFrom::Start(offset))?;
            file_ref.read_exact(&mut buf)?;
        }

        let computed_hash = if total_segments <= 1 {
            *blake3::hash(&buf).as_bytes()
        } else {
            pb_crypto::hash::segment_cv(last_seg_idx as u64, &buf)
        };

        if computed_hash == expected_hash {
            Ok(Some(build_compact_bitmap(
                seg_map.keys().copied(),
                total_segments,
            )))
        } else {
            // Mismatch detected: drop the last completed segment and the one immediately preceding it (§6.11 Step 3).
            let mut pruned = seg_map.clone();
            pruned.remove(&last_seg_idx);
            if last_seg_idx > 0 {
                pruned.remove(&(last_seg_idx - 1));
            }

            if pruned.is_empty() {
                Ok(None)
            } else {
                Ok(Some(build_compact_bitmap(
                    pruned.keys().copied(),
                    total_segments,
                )))
            }
        }
    }
}

fn hash_part_segment(
    part_file: &File,
    expected_file_size: u64,
    total_segments: u64,
    seg_idx: u32,
) -> Result<[u8; 32], StorageError> {
    let offset = (seg_idx as u64).saturating_mul(SEGMENT_LEN);
    if offset >= expected_file_size {
        return Err(StorageError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "segment offset beyond file size",
        )));
    }
    let seg_len = std::cmp::min(SEGMENT_LEN, expected_file_size - offset) as usize;
    let mut buf = vec![0u8; seg_len];

    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        let mut read_bytes = 0;
        while read_bytes < seg_len {
            let n = part_file.read_at(
                &mut buf[read_bytes..],
                offset.saturating_add(read_bytes as u64),
            )?;
            if n == 0 {
                return Err(StorageError::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "short read on .part segment",
                )));
            }
            read_bytes += n;
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let mut read_bytes = 0;
        while read_bytes < seg_len {
            let n = part_file.seek_read(
                &mut buf[read_bytes..],
                offset.saturating_add(read_bytes as u64),
            )?;
            if n == 0 {
                return Err(StorageError::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "short read on .part segment",
                )));
            }
            read_bytes += n;
        }
    }

    #[cfg(not(any(unix, windows)))]
    {
        let mut file_ref = part_file;
        file_ref.seek(SeekFrom::Start(offset))?;
        file_ref.read_exact(&mut buf)?;
    }

    if total_segments <= 1 {
        Ok(*blake3::hash(&buf).as_bytes())
    } else {
        Ok(pb_crypto::hash::segment_cv(seg_idx as u64, &buf))
    }
}

impl JournalState {
    /// Deterministically matches a `.part` file on disk to its exact journal `file_key`
    /// by verifying the BLAKE3 hash/CV of a completed segment recorded in the journal.
    pub fn match_part_file(
        &self,
        part_file: &File,
        expected_file_size: u64,
    ) -> Option<([u8; 16], u32)> {
        if expected_file_size == 0 {
            return None;
        }
        let total_segments = expected_file_size.div_ceil(SEGMENT_LEN);
        let mut seg_hash_cache: HashMap<u32, Option<[u8; 32]>> = HashMap::new();

        for (&key, seg_map) in &self.completed_segments {
            if seg_map.is_empty()
                || self.completed_files.contains(&key)
                || self.aborted_files.contains(&key)
            {
                continue;
            }

            let Some((&last_seg_idx, &expected_hash)) = seg_map.iter().next_back() else {
                continue;
            };
            if (last_seg_idx as u64) >= total_segments {
                continue;
            }

            let computed = *seg_hash_cache.entry(last_seg_idx).or_insert_with(|| {
                hash_part_segment(part_file, expected_file_size, total_segments, last_seg_idx).ok()
            });

            if computed == Some(expected_hash) {
                return Some((key, seg_map.len() as u32));
            }

            if let Some((&first_seg_idx, &first_expected)) = seg_map.iter().next() {
                if first_seg_idx != last_seg_idx && (first_seg_idx as u64) < total_segments {
                    let first_computed =
                        *seg_hash_cache.entry(first_seg_idx).or_insert_with(|| {
                            hash_part_segment(
                                part_file,
                                expected_file_size,
                                total_segments,
                                first_seg_idx,
                            )
                            .ok()
                        });
                    if first_computed == Some(first_expected) {
                        return Some((key, seg_map.len() as u32));
                    }
                }
            }
        }

        None
    }
}

/// Builds a compact LSB-first bitfield representing completed segments.
fn build_compact_bitmap(
    seg_indices: impl IntoIterator<Item = u32>,
    total_segments: u64,
) -> Vec<u8> {
    let num_bytes = total_segments.div_ceil(8) as usize;
    let mut bitmap = vec![0u8; std::cmp::max(1, num_bytes)];

    for idx in seg_indices {
        let byte_idx = (idx / 8) as usize;
        let bit_idx = idx % 8;
        if byte_idx < bitmap.len() {
            bitmap[byte_idx] |= 1 << bit_idx;
        }
    }

    bitmap
}

/// Checks whether a specific segment index is marked complete in the compact bitfield.
#[must_use]
pub fn is_segment_complete(bitmap: &[u8], seg_idx: u32) -> bool {
    let byte_idx = (seg_idx / 8) as usize;
    let bit_idx = seg_idx % 8;
    bitmap
        .get(byte_idx)
        .is_some_and(|&byte| (byte & (1 << bit_idx)) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_record_codec_crc_protection() {
        let rec = JournalRecord {
            record_type: JournalRecordType::FileDone,
            key: [7u8; 16],
            seg_index: 0,
            hash: [9u8; 32],
        };

        let mut encoded = rec.encode();
        assert_eq!(encoded.len(), 57);

        let decoded = JournalRecord::decode(&encoded).unwrap();
        assert_eq!(decoded, rec);

        // Tamper with one byte in body
        encoded[10] ^= 0x42;
        let err = JournalRecord::decode(&encoded).unwrap_err();
        match err {
            StorageError::CrcMismatch { .. } => {}
            other => panic!("expected CrcMismatch, got {other:?}"),
        }
    }

    #[test]
    fn test_compute_pack_key_order() {
        let k1 = [1u8; 16];
        let k2 = [2u8; 16];
        let pack_key_a = compute_pack_key(&[k1, k2]);
        let pack_key_b = compute_pack_key(&[k2, k1]);
        assert_ne!(pack_key_a, pack_key_b, "pack key must be order-sensitive");
    }

    #[test]
    fn test_file_abort_clears_completed_segments() {
        let temp_dir = tempfile::tempdir().unwrap();
        let path = temp_dir.path().join("abort.journal");
        let mut journal = Journal::open_or_create(&path).unwrap();

        let key = [99u8; 16];
        let seg_rec = JournalRecord {
            record_type: JournalRecordType::SegDone,
            key,
            seg_index: 0,
            hash: [1u8; 32],
        };
        journal.append_batch(&[seg_rec], true).unwrap();
        assert!(journal.state().completed_segments.contains_key(&key));

        let abort_rec = JournalRecord {
            record_type: JournalRecordType::FileAbort,
            key,
            seg_index: 0,
            hash: [0u8; 32],
        };
        journal.append_batch(&[abort_rec], true).unwrap();
        assert!(!journal.state().completed_segments.contains_key(&key));
        assert!(journal.state().aborted_files.contains(&key));
    }
}
