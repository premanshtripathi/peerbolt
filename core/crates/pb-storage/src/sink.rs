// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Storage sinks, preallocation, and positional I/O per `docs/ARCHITECTURE.md`
//!
//! Provides capability-sandboxed filesystem operations rooted in `cap_std::fs::Dir`,
//! preallocated positional `.part` writers, atomic finalizers with modification time
//! restoration, and raw file descriptor sinks for Android MediaStore.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pb_proto::messages::FsCaps;

use crate::error::StorageError;
use crate::sanitize::SafeRelativePath;

/// Durability policy governing disk syncs and directory flushes (§7.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DurabilityMode {
    /// No per-file sync; data remains in OS page cache until session end or OS flush.
    Fast,
    /// `sync_data` per completed file/pack, followed by atomic rename and parent dir sync.
    #[default]
    Safe,
    /// Safe mode plus verify-after-write and `F_FULLFSYNC` on macOS.
    Paranoid,
}

/// Abstract destination sink for receiving file contents (Appendix B.1).
pub trait FileSink: Send + Sync {
    /// Writes `buf` at `offset`, looping until all bytes are written.
    ///
    /// Positional writes do not advance a shared file pointer and are thread-safe.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on write failure.
    fn write_at(&self, offset: u64, buf: &[u8]) -> Result<(), StorageError>;

    /// Writes `buf` at `offset` (or buffers it when sequential VDL reordering is active)
    /// and returns every `(offset, len)` range actually written to the OS file handle.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on write failure.
    fn write_at_tracked(&self, offset: u64, buf: &[u8]) -> Result<Vec<(u64, usize)>, StorageError> {
        self.write_at(offset, buf)?;
        Ok(vec![(offset, buf.len())])
    }

    /// Reads up to `buf.len()` bytes at `offset` into `buf`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on read failure.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, StorageError>;

    /// Flushes any in-memory write-reordering buffer to the OS page cache without issuing
    /// an `fsync`, returning every `(offset, len)` range flushed.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on write failure.
    fn flush_buffered_tracked(&self) -> Result<Vec<(u64, usize)>, StorageError> {
        Ok(Vec::new())
    }

    /// Syncs data already written to the OS file handle without draining buffered
    /// out-of-order writes ahead of the sequential VDL frontier.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on sync failure.
    fn sync_committed_data(&self) -> Result<(), StorageError> {
        self.sync_data()
    }

    /// Flushes all buffered writes and syncs data to durable storage according to `DurabilityMode`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on sync failure.
    fn sync_data(&self) -> Result<(), StorageError>;

    /// Finalizes the file: flushes data, atomically renames `.part` to final name,
    /// restores modification time, and optionally sets Mark-of-the-Web quarantine (§7.8).
    ///
    /// # Errors
    /// Returns `StorageError::Io` on rename or metadata failure.
    fn finalize(
        self: Box<Self>,
        mtime_ns: Option<i64>,
        untrusted_quarantine: bool,
    ) -> Result<PathBuf, StorageError>;

    /// Aborts the transfer, removing the `.part` file unless `keep_partial` is true.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on cleanup failure.
    fn abort(self: Box<Self>, keep_partial: bool) -> Result<(), StorageError>;
}

/// Minimum file size on Windows to enable the sequential VDL reorder buffer (1 segment = 8 MiB).
#[cfg(windows)]
const WINDOWS_REORDER_MIN_FILE_SIZE: u64 = 8 * 1024 * 1024;

/// Hard memory ceiling per Windows large-file sink for out-of-order segment buffering (8 x 8 MiB).
#[cfg(windows)]
const WINDOWS_REORDER_MAX_BYTES: usize = 64 * 1024 * 1024;

/// Reserves storage blocks and sets logical EOF to `size` without triggering
/// userspace zero-fill loops on filesystems that lack native preallocation.
pub(crate) fn preallocate_file(file: &File, size: u64) -> std::io::Result<()> {
    if size == 0 {
        return Ok(());
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use std::os::unix::io::AsRawFd;
        if let Ok(len) = libc::off_t::try_from(size) {
            loop {
                // SAFETY: Calling Linux/Android `fallocate` with mode 0 on a valid open FD.
                let ret = unsafe { libc::fallocate(file.as_raw_fd(), 0, 0, len) };
                if ret == 0 {
                    if file.metadata().map(|m| m.len() != size).unwrap_or(true) {
                        file.set_len(size)?;
                    }
                    return Ok(());
                }
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                // Unsupported filesystem (exFAT, FAT32, FUSE, etc.): fall back directly to
                // `set_len` rather than glibc/bionic's zero-filling `posix_fallocate` emulation.
                return file.set_len(size);
            }
        }
        file.set_len(size)
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use std::os::unix::io::AsRawFd;
        if let Ok(len) = libc::off_t::try_from(size) {
            let mut fstore = libc::fstore_t {
                fst_flags: libc::F_ALLOCATECONTIG | libc::F_ALLOCATEALL,
                fst_posmode: libc::F_PEOFPOSMODE,
                fst_offset: 0,
                fst_length: len,
                fst_bytesalloc: 0,
            };
            // SAFETY: Valid open FD and initialized `fstore_t` struct.
            let ret = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_PREALLOCATE, &mut fstore) };
            if ret == -1 {
                fstore.fst_flags = libc::F_ALLOCATEALL;
                fstore.fst_bytesalloc = 0;
                // SAFETY: Retry non-contiguous full allocation on the same open FD.
                let _ = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_PREALLOCATE, &mut fstore) };
            }
        }
        if file.metadata().map(|m| m.len() < size).unwrap_or(true) {
            file.set_len(size)?;
        }
        Ok(())
    }

    #[cfg(windows)]
    {
        if fs2::FileExt::allocate(file, size).is_err() {
            file.set_len(size)?;
        }
        Ok(())
    }

    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        windows
    )))]
    {
        file.set_len(size)
    }
}

/// Bounded in-order write reorder buffer used on Windows NTFS to prevent out-of-order
/// parallel writes from jumping ahead of Valid Data Length (VDL) and triggering
/// synchronous kernel zero-filling across the gap.
///
/// Never blocks waiting for earlier segments: exceeding `max_bytes` flushes the
/// lowest-offset pending chunks immediately so RAM stays strictly bounded and deadlocks
/// are structurally impossible.
pub(crate) struct SequentialWriteReorderBuffer {
    frontier: u64,
    pending: BTreeMap<u64, Vec<u8>>,
    buffered_bytes: usize,
    max_bytes: usize,
}

impl SequentialWriteReorderBuffer {
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub(crate) fn new(max_bytes: usize) -> Self {
        Self {
            frontier: 0,
            pending: BTreeMap::new(),
            buffered_bytes: 0,
            max_bytes: max_bytes.max(1),
        }
    }

    fn emit<F>(
        &mut self,
        offset: u64,
        data: &[u8],
        write_fn: &mut F,
        written: &mut Vec<(u64, usize)>,
    ) -> Result<(), StorageError>
    where
        F: FnMut(u64, &[u8]) -> Result<(), StorageError>,
    {
        write_fn(offset, data)?;
        written.push((offset, data.len()));
        let end = offset.saturating_add(data.len() as u64);
        if end > self.frontier {
            self.frontier = end;
        }
        Ok(())
    }

    fn drain_contiguous<F>(
        &mut self,
        write_fn: &mut F,
        written: &mut Vec<(u64, usize)>,
    ) -> Result<(), StorageError>
    where
        F: FnMut(u64, &[u8]) -> Result<(), StorageError>,
    {
        while let Some((&k, _)) = self.pending.first_key_value() {
            if k > self.frontier {
                break;
            }
            let (off, data) = self.pending.pop_first().unwrap();
            self.buffered_bytes = self.buffered_bytes.saturating_sub(data.len());
            self.emit(off, &data, write_fn, written)?;
        }
        Ok(())
    }

    fn flush_overlapping_before<F>(
        &mut self,
        offset: u64,
        end: u64,
        write_fn: &mut F,
        written: &mut Vec<(u64, usize)>,
    ) -> Result<(), StorageError>
    where
        F: FnMut(u64, &[u8]) -> Result<(), StorageError>,
    {
        // Entries in `pending` are maintained strictly disjoint and sorted by offset.
        // Any overlap with `[offset, end)` must either be the last entry starting `< end`
        // extending past `offset`, or an entry starting within `offset..end`.
        let has_overlap = self
            .pending
            .range(..end)
            .next_back()
            .is_some_and(|(&k, v)| k.saturating_add(v.len() as u64) > offset)
            || self.pending.range(offset..end).next().is_some();

        if has_overlap {
            while let Some((&k, _)) = self.pending.first_key_value() {
                if k >= end {
                    break;
                }
                let (off, data) = self.pending.pop_first().unwrap();
                self.buffered_bytes = self.buffered_bytes.saturating_sub(data.len());
                self.emit(off, &data, write_fn, written)?;
            }
        }
        Ok(())
    }

    pub(crate) fn write_at<F>(
        &mut self,
        offset: u64,
        buf: &[u8],
        mut write_fn: F,
    ) -> Result<Vec<(u64, usize)>, StorageError>
    where
        F: FnMut(u64, &[u8]) -> Result<(), StorageError>,
    {
        let mut written = Vec::new();
        if buf.is_empty() {
            return Ok(written);
        }
        let end = offset.saturating_add(buf.len() as u64);

        if offset <= self.frontier {
            self.flush_overlapping_before(offset, end, &mut write_fn, &mut written)?;
            self.emit(offset, buf, &mut write_fn, &mut written)?;
            self.drain_contiguous(&mut write_fn, &mut written)?;
            return Ok(written);
        }

        if buf.len() >= self.max_bytes {
            while let Some((&k, _)) = self.pending.first_key_value() {
                if k >= end {
                    break;
                }
                let (off, data) = self.pending.pop_first().unwrap();
                self.buffered_bytes = self.buffered_bytes.saturating_sub(data.len());
                self.emit(off, &data, &mut write_fn, &mut written)?;
            }
            self.emit(offset, buf, &mut write_fn, &mut written)?;
            self.drain_contiguous(&mut write_fn, &mut written)?;
            return Ok(written);
        }

        // Exact-range segment retry in buffer: replace in place without forcing a VDL jump.
        if self
            .pending
            .get(&offset)
            .is_some_and(|existing| existing.len() == buf.len())
        {
            self.pending.insert(offset, buf.to_vec());
            return Ok(written);
        }

        self.flush_overlapping_before(offset, end, &mut write_fn, &mut written)?;
        if offset <= self.frontier {
            self.emit(offset, buf, &mut write_fn, &mut written)?;
            self.drain_contiguous(&mut write_fn, &mut written)?;
            return Ok(written);
        }

        self.buffered_bytes = self.buffered_bytes.saturating_add(buf.len());
        self.pending.insert(offset, buf.to_vec());

        while self.buffered_bytes > self.max_bytes {
            let Some((off, data)) = self.pending.pop_first() else {
                self.buffered_bytes = 0;
                break;
            };
            self.buffered_bytes = self.buffered_bytes.saturating_sub(data.len());
            self.emit(off, &data, &mut write_fn, &mut written)?;
            self.drain_contiguous(&mut write_fn, &mut written)?;
        }
        Ok(written)
    }

    pub(crate) fn flush_all<F>(
        &mut self,
        mut write_fn: F,
    ) -> Result<Vec<(u64, usize)>, StorageError>
    where
        F: FnMut(u64, &[u8]) -> Result<(), StorageError>,
    {
        let mut written = Vec::with_capacity(self.pending.len());
        while let Some((off, data)) = self.pending.pop_first() {
            self.buffered_bytes = self.buffered_bytes.saturating_sub(data.len());
            self.emit(off, &data, &mut write_fn, &mut written)?;
        }
        Ok(written)
    }
}

/// Positional file sink rooted inside a `cap_std::fs::Dir` capability handle.
pub struct LocalFileSink {
    file: File,
    part_path: PathBuf,
    final_path: PathBuf,
    root_dir: cap_std::fs::Dir,
    root_path: PathBuf,
    durability: DurabilityMode,
    reorder: Option<Mutex<SequentialWriteReorderBuffer>>,
}

impl LocalFileSink {
    fn write_raw_at(&self, mut offset: u64, mut buf: &[u8]) -> Result<(), StorageError> {
        while !buf.is_empty() {
            #[cfg(unix)]
            let n = {
                use std::os::unix::fs::FileExt;
                self.file.write_at(buf, offset)?
            };

            #[cfg(windows)]
            let n = {
                use std::os::windows::fs::FileExt;
                self.file.seek_write(buf, offset)?
            };

            #[cfg(not(any(unix, windows)))]
            let n = {
                // Fallback for non-Unix, non-Windows targets
                let mut file_ref = &self.file;
                use std::io::{Seek, SeekFrom, Write};
                file_ref.seek(SeekFrom::Start(offset))?;
                file_ref.write(buf)?
            };

            if n == 0 {
                return Err(StorageError::Io(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "zero bytes written in positional write_at",
                )));
            }
            buf = &buf[n..];
            offset = offset.saturating_add(n as u64);
        }
        Ok(())
    }

    fn sync_file_handle(&self) -> Result<(), StorageError> {
        match self.durability {
            DurabilityMode::Fast => Ok(()),
            DurabilityMode::Safe => {
                self.file.sync_data()?;
                Ok(())
            }
            DurabilityMode::Paranoid => {
                self.file.sync_all()?;
                #[cfg(target_os = "macos")]
                {
                    use std::os::unix::io::AsRawFd;
                    // SAFETY: Calling fcntl with F_FULLFSYNC on an open valid file descriptor is safe.
                    let _ = unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_FULLFSYNC) };
                }
                Ok(())
            }
        }
    }
}

/// Retries `rename` on Windows when Defender/Indexer briefly holds `.pbpart` open
/// with `ERROR_ACCESS_DENIED (5)`, `ERROR_SHARING_VIOLATION (32)`, or `ERROR_LOCK_VIOLATION (33)`.
#[cfg(windows)]
fn is_transient_win_lock(err: &std::io::Error) -> bool {
    matches!(err.raw_os_error(), Some(5) | Some(32) | Some(33))
}

#[cfg(windows)]
fn rename_in_root(root_dir: &cap_std::fs::Dir, from: &Path, to: &Path) -> std::io::Result<()> {
    const BACKOFF_MS: [u64; 9] = [5, 10, 20, 40, 60, 100, 150, 200, 250];
    let mut attempt = 0usize;
    loop {
        match root_dir.rename(from, root_dir, to) {
            Ok(()) => return Ok(()),
            Err(e) if is_transient_win_lock(&e) && attempt < BACKOFF_MS.len() => {
                std::thread::sleep(std::time::Duration::from_millis(BACKOFF_MS[attempt]));
                attempt += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(not(windows))]
fn rename_in_root(root_dir: &cap_std::fs::Dir, from: &Path, to: &Path) -> std::io::Result<()> {
    root_dir.rename(from, root_dir, to)
}

#[cfg(windows)]
fn remove_in_root(root_dir: &cap_std::fs::Dir, path: &Path) -> std::io::Result<()> {
    const BACKOFF_MS: [u64; 6] = [5, 10, 20, 40, 80, 150];
    let mut attempt = 0usize;
    loop {
        match root_dir.remove_file(path) {
            Ok(()) => return Ok(()),
            Err(e) if is_transient_win_lock(&e) && attempt < BACKOFF_MS.len() => {
                std::thread::sleep(std::time::Duration::from_millis(BACKOFF_MS[attempt]));
                attempt += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(not(windows))]
fn remove_in_root(root_dir: &cap_std::fs::Dir, path: &Path) -> std::io::Result<()> {
    root_dir.remove_file(path)
}

impl FileSink for LocalFileSink {
    fn write_at(&self, offset: u64, buf: &[u8]) -> Result<(), StorageError> {
        let _ = self.write_at_tracked(offset, buf)?;
        Ok(())
    }

    fn write_at_tracked(&self, offset: u64, buf: &[u8]) -> Result<Vec<(u64, usize)>, StorageError> {
        if let Some(ref reorder) = self.reorder {
            let mut guard = reorder.lock().unwrap_or_else(|e| e.into_inner());
            return guard.write_at(offset, buf, |off, data| self.write_raw_at(off, data));
        }
        self.write_raw_at(offset, buf)?;
        Ok(vec![(offset, buf.len())])
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, StorageError> {
        let _ = self.flush_buffered_tracked()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            Ok(self.file.read_at(buf, offset)?)
        }

        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            Ok(self.file.seek_read(buf, offset)?)
        }

        #[cfg(not(any(unix, windows)))]
        {
            let mut file_ref = &self.file;
            use std::io::{Read, Seek, SeekFrom};
            file_ref.seek(SeekFrom::Start(offset))?;
            Ok(file_ref.read(buf)?)
        }
    }

    fn flush_buffered_tracked(&self) -> Result<Vec<(u64, usize)>, StorageError> {
        if let Some(ref reorder) = self.reorder {
            let mut guard = reorder.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.pending.is_empty() {
                return guard.flush_all(|off, data| self.write_raw_at(off, data));
            }
        }
        Ok(Vec::new())
    }

    fn sync_committed_data(&self) -> Result<(), StorageError> {
        self.sync_file_handle()
    }

    fn sync_data(&self) -> Result<(), StorageError> {
        let _ = self.flush_buffered_tracked()?;
        self.sync_file_handle()
    }

    fn finalize(
        self: Box<Self>,
        mtime_ns: Option<i64>,
        untrusted_quarantine: bool,
    ) -> Result<PathBuf, StorageError> {
        // 1. Drain any buffered segments and sync data per durability mode
        let _ = self.flush_buffered_tracked()?;
        if self.durability != DurabilityMode::Fast {
            self.file.sync_data()?;
        }

        // Close file before renaming to ensure Windows file locking is released
        drop(self.file);

        // 2. Atomic rename inside capability root: `<name>.part` -> `<name>`
        rename_in_root(&self.root_dir, &self.part_path, &self.final_path)?;

        let full_final_path = self.root_path.join(&self.final_path);

        #[cfg(windows)]
        let fs_final_path = crate::sanitize::to_extended_win32_path(&full_final_path);
        #[cfg(not(windows))]
        let fs_final_path = full_final_path.clone();

        // 3. Set modification timestamp
        if let Some(ns) = mtime_ns {
            let sys_time = if ns >= 0 {
                std::time::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(ns as u64))
            } else {
                std::time::UNIX_EPOCH
                    .checked_sub(std::time::Duration::from_nanos(ns.unsigned_abs()))
            };
            if let Some(ts) = sys_time {
                let times = std::fs::FileTimes::new().set_accessed(ts).set_modified(ts);
                if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&fs_final_path) {
                    let _ = file.set_times(times);
                }
            }
        }

        // 4. OS quarantine tagging for untrusted senders (§7.8)
        if untrusted_quarantine {
            #[cfg(windows)]
            {
                let zone_path = format!("{}:Zone.Identifier", fs_final_path.display());
                let _ = std::fs::write(zone_path, b"[ZoneTransfer]\r\nZoneId=3\r\n");
            }
            #[cfg(target_os = "macos")]
            {
                use std::ffi::CString;
                use std::os::unix::ffi::OsStrExt;
                if let Ok(c_path) = CString::new(full_final_path.as_os_str().as_bytes()) {
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let val = format!("0081;{ts:08x};PeerBolt;");
                    let attr = b"com.apple.quarantine\0";
                    // SAFETY: c_path and attr are NUL-terminated; val pointer/len are valid.
                    unsafe {
                        let _ = libc::setxattr(
                            c_path.as_ptr(),
                            attr.as_ptr().cast(),
                            val.as_ptr().cast(),
                            val.len(),
                            0,
                            libc::XATTR_NOFOLLOW,
                        );
                    }
                }
            }
        }

        // 5. Parent directory sync on Unix in Safe or Paranoid mode
        #[cfg(unix)]
        if self.durability != DurabilityMode::Fast {
            if let Some(parent) = self.final_path.parent() {
                if !parent.as_os_str().is_empty() {
                    if let Ok(dir) = self.root_dir.open_dir(parent) {
                        use std::os::unix::io::AsRawFd;
                        // SAFETY: fsync on an open valid directory file descriptor is safe.
                        unsafe {
                            let _ = libc::fsync(dir.as_raw_fd());
                        }
                    }
                } else {
                    use std::os::unix::io::AsRawFd;
                    // SAFETY: fsync on an open valid directory file descriptor is safe.
                    unsafe {
                        let _ = libc::fsync(self.root_dir.as_raw_fd());
                    }
                }
            } else {
                use std::os::unix::io::AsRawFd;
                // SAFETY: fsync on an open valid directory file descriptor is safe.
                unsafe {
                    let _ = libc::fsync(self.root_dir.as_raw_fd());
                }
            }
        }

        Ok(full_final_path)
    }

    fn abort(self: Box<Self>, keep_partial: bool) -> Result<(), StorageError> {
        if keep_partial {
            let _ = self.flush_buffered_tracked();
        }
        drop(self.file);
        if !keep_partial {
            let _ = remove_in_root(&self.root_dir, &self.part_path);
        }
        Ok(())
    }
}

/// Lightweight, filesystem-agnostic metadata for collision & idempotency checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMetadataLite {
    /// `true` if the entry is a regular file (not a directory or symlink).
    pub is_file: bool,
    /// File length in bytes.
    pub len: u64,
    /// Last modification timestamp, when available.
    pub modified: Option<std::time::SystemTime>,
}

impl FileMetadataLite {
    /// Returns `true` if this entry is a regular file.
    #[must_use]
    pub fn is_file(&self) -> bool {
        self.is_file
    }

    /// Returns the entry length in bytes.
    #[must_use]
    pub fn len(&self) -> u64 {
        self.len
    }

    /// Returns `true` if the entry has zero bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the entry modification time, or `NotFound` if unavailable.
    ///
    /// # Errors
    /// Returns `std::io::ErrorKind::Unsupported` if the backend does not supply mtime.
    pub fn modified(&self) -> std::io::Result<std::time::SystemTime> {
        self.modified.ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::Unsupported, "mtime unavailable")
        })
    }
}

/// Platform-neutral destination storage provider used by the receiver pipeline (§7.6, §8.2).
///
/// Implemented by [`LocalDirStorageProvider`] (POSIX / Windows `cap-std` directories) and
/// [`crate::scoped::ScopedStorageProvider`] (Android `MediaStore.Downloads` & SAF tree URIs).
pub trait StorageProvider: Send + Sync {
    /// Destination filesystem capabilities (§7.6).
    fn fs_caps(&self) -> FsCaps;

    /// Returns available free space in bytes at the destination root.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on probe failure.
    fn free_space(&self) -> Result<u64, StorageError>;

    /// Returns total volume capacity in bytes at the destination root.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on probe failure.
    fn total_space(&self) -> Result<u64, StorageError>;

    /// Recursively ensures `rel` directory exists within the destination root.
    ///
    /// # Errors
    /// Returns `StorageError::Io` if directory creation fails.
    fn create_dir_all(&self, rel: &Path) -> Result<(), StorageError>;

    /// Rejects any symlink component along `rel` inside the destination root.
    ///
    /// # Errors
    /// Returns `StorageError::Io` with `PermissionDenied` if a symlink is encountered.
    fn reject_symlink_components(&self, rel: &Path) -> Result<(), StorageError>;

    /// Returns `true` if a completed entry already exists at `rel`.
    fn path_exists(&self, rel: &Path) -> bool;

    /// Returns metadata for an existing entry at `rel`.
    ///
    /// # Errors
    /// Returns `std::io::Error` if the entry does not exist or cannot be queried.
    fn file_metadata(&self, rel: &Path) -> std::io::Result<FileMetadataLite>;

    /// Opens an existing regular file (e.g. a `.part` file during crash resume) for reading.
    ///
    /// # Errors
    /// Returns `std::io::Error` if the file cannot be opened.
    fn open_existing_file(&self, rel: &Path) -> std::io::Result<File>;

    /// Creates or re-opens a positional [`FileSink`] for `safe_rel_path`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on allocation or open failure.
    fn create_sink(
        &self,
        safe_rel_path: &SafeRelativePath,
        size: u64,
        resume: bool,
        durability: DurabilityMode,
    ) -> Result<Box<dyn FileSink>, StorageError>;

    /// Returns `true` if `sync_pack_boundary` durably flushes both file data and directory
    /// renames for all pack members finalized since the previous barrier (e.g. Linux `syncfs`).
    fn supports_pack_boundary_sync(&self) -> bool {
        false
    }

    /// Flushes all pending file data and directory renames for a completed `PACK_BLOCK`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` if the underlying filesystem sync fails.
    fn sync_pack_boundary(&self) -> Result<(), StorageError> {
        Ok(())
    }
}

/// Callback invoked when a [`RawFdFileSink`] finalizes with optional mtime restoration.
#[cfg(unix)]
pub type RawFdFinalizeCb =
    Box<dyn FnOnce(Option<i64>) -> Result<PathBuf, StorageError> + Send + Sync>;

/// Callback invoked when a [`RawFdFileSink`] aborts (`keep_partial` controls retention).
#[cfg(unix)]
pub type RawFdAbortCb = Box<dyn FnOnce(bool) -> Result<(), StorageError> + Send + Sync>;

/// Raw file descriptor sink for Android `MediaStore` and SAF documents (Appendix B.1, §8.2).
#[cfg(unix)]
pub struct RawFdFileSink {
    file: File,
    durability: DurabilityMode,
    finalize_cb: Option<RawFdFinalizeCb>,
    abort_cb: Option<RawFdAbortCb>,
}

#[cfg(unix)]
impl RawFdFileSink {
    /// Creates a sink from an owned raw file descriptor.
    ///
    /// # Safety
    /// The caller must ensure that `fd` is a valid, open file descriptor,
    /// and grants exclusive ownership to `RawFdFileSink`.
    pub unsafe fn from_raw_fd(
        fd: std::os::unix::io::RawFd,
        durability: DurabilityMode,
        finalize_cb: Box<dyn FnOnce() -> Result<PathBuf, StorageError> + Send + Sync>,
    ) -> Self {
        // SAFETY: Upheld by caller.
        unsafe {
            Self::from_raw_fd_with_callbacks(
                fd,
                durability,
                Box::new(move |_mtime_ns| finalize_cb()),
                None,
            )
        }
    }

    /// Creates a sink from an owned raw file descriptor with explicit finalize and abort hooks.
    ///
    /// # Safety
    /// The caller must ensure that `fd` is a valid, open file descriptor,
    /// and grants exclusive ownership to `RawFdFileSink`.
    pub unsafe fn from_raw_fd_with_callbacks(
        fd: std::os::unix::io::RawFd,
        durability: DurabilityMode,
        finalize_cb: RawFdFinalizeCb,
        abort_cb: Option<RawFdAbortCb>,
    ) -> Self {
        use std::os::unix::io::FromRawFd;
        // SAFETY: The caller guarantees exclusive ownership of the valid file descriptor `fd`.
        let file = unsafe { File::from_raw_fd(fd) };
        Self {
            file,
            durability,
            finalize_cb: Some(finalize_cb),
            abort_cb,
        }
    }
}

#[cfg(unix)]
impl FileSink for RawFdFileSink {
    fn write_at(&self, mut offset: u64, mut buf: &[u8]) -> Result<(), StorageError> {
        use std::os::unix::fs::FileExt;
        while !buf.is_empty() {
            let n = self.file.write_at(buf, offset)?;
            if n == 0 {
                return Err(StorageError::Io(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "zero bytes written in RawFdFileSink write_at",
                )));
            }
            buf = &buf[n..];
            offset = offset.saturating_add(n as u64);
        }
        Ok(())
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, StorageError> {
        use std::os::unix::fs::FileExt;
        Ok(self.file.read_at(buf, offset)?)
    }

    fn sync_data(&self) -> Result<(), StorageError> {
        if self.durability != DurabilityMode::Fast {
            self.file.sync_data()?;
        }
        Ok(())
    }

    fn finalize(
        mut self: Box<Self>,
        mtime_ns: Option<i64>,
        _untrusted_quarantine: bool,
    ) -> Result<PathBuf, StorageError> {
        // Android FUSE already flushes incrementally via periodic group commits; a final
        // synchronous fdatasync over FUSE before renameDocument/IS_PENDING=0 causes a 99-100% stall.
        #[cfg(not(target_os = "android"))]
        if self.durability != DurabilityMode::Fast {
            self.file.sync_data()?;
        }
        drop(self.file);

        if let Some(cb) = self.finalize_cb.take() {
            cb(mtime_ns)
        } else {
            Ok(PathBuf::new())
        }
    }

    fn abort(mut self: Box<Self>, keep_partial: bool) -> Result<(), StorageError> {
        drop(self.file);
        if let Some(cb) = self.abort_cb.take() {
            cb(keep_partial)?;
        }
        Ok(())
    }
}

/// Provider managing file sinks and capability probes inside a destination root directory (§7.6).
pub struct LocalDirStorageProvider {
    root_path: PathBuf,
    root_dir: cap_std::fs::Dir,
    caps: FsCaps,
}

impl LocalDirStorageProvider {
    /// Opens the destination root with ambient authority, probing filesystem capabilities.
    ///
    /// # Errors
    /// Returns `StorageError::Io` if directory cannot be created or opened.
    pub fn open(root_path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let root_path = root_path.as_ref().to_path_buf();
        std::fs::create_dir_all(&root_path)?;

        let root_dir = cap_std::fs::Dir::open_ambient_dir(&root_path, cap_std::ambient_authority())
            .map_err(StorageError::Io)?;

        let caps = Self::probe_fs_caps(&root_path, &root_dir);

        Ok(Self {
            root_path,
            root_dir,
            caps,
        })
    }

    /// Root filesystem path.
    #[must_use]
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// Capability handle for the root directory.
    #[must_use]
    pub fn root_dir(&self) -> &cap_std::fs::Dir {
        &self.root_dir
    }

    /// Destination filesystem capabilities (§7.6).
    #[must_use]
    pub fn fs_caps(&self) -> FsCaps {
        self.caps.clone()
    }

    /// Overrides probed filesystem capabilities (used by tests simulating Windows/macOS filesystems).
    #[must_use]
    pub fn with_fs_caps(mut self, caps: FsCaps) -> Self {
        self.caps = caps;
        self
    }

    /// Returns available free space in bytes at the destination root.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    pub fn free_space(&self) -> Result<u64, StorageError> {
        fs2::available_space(&self.root_path).map_err(StorageError::Io)
    }

    /// Returns total volume capacity in bytes at the destination root (#41e / E2).
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    pub fn total_space(&self) -> Result<u64, StorageError> {
        fs2::total_space(&self.root_path).map_err(StorageError::Io)
    }

    /// Checks whether a relative path exists inside the capability root without following symlinks.
    #[must_use]
    pub fn path_exists(&self, rel: &Path) -> bool {
        self.root_dir.symlink_metadata(rel).is_ok()
    }

    /// Returns metadata for an existing non-symlink entry inside the capability root.
    pub fn symlink_metadata(&self, rel: &Path) -> std::io::Result<cap_std::fs::Metadata> {
        self.root_dir.symlink_metadata(rel)
    }

    /// Opens an existing regular file strictly within the `cap_std` capability root.
    pub fn open_existing_file(&self, rel: &Path) -> std::io::Result<File> {
        let meta = self.root_dir.symlink_metadata(rel)?;
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "refusing to open symlink inside destination root",
            ));
        }
        self.root_dir.open(rel).map(cap_std::fs::File::into_std)
    }

    /// Rejects any symlink component along `rel` inside the capability root.
    pub fn reject_symlink_components(&self, rel: &Path) -> Result<(), StorageError> {
        let mut prefix = PathBuf::new();
        for comp in rel.components() {
            prefix.push(comp);
            if let Ok(meta) = self.root_dir.symlink_metadata(&prefix) {
                if meta.file_type().is_symlink() {
                    return Err(StorageError::Io(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!(
                            "refusing to traverse or overwrite symlink: {}",
                            prefix.display()
                        ),
                    )));
                }
            }
        }
        Ok(())
    }

    /// Creates or re-opens a `.part` sink for `safe_rel_path`, preallocating `size` bytes (§7.6).
    ///
    /// # Errors
    /// Returns `StorageError::Io` on filesystem failure.
    pub fn create_sink(
        &self,
        safe_rel_path: &SafeRelativePath,
        size: u64,
        resume: bool,
        durability: DurabilityMode,
    ) -> Result<Box<dyn FileSink>, StorageError> {
        let final_path = safe_rel_path.as_path().to_path_buf();

        // Construct .pbpart path: `<final_path>.pbpart`
        let mut part_os = final_path.as_os_str().to_os_string();
        part_os.push(".pbpart");
        let part_path = PathBuf::from(part_os);

        // Reject any pre-existing symlink on parent directories, target, or .part path
        self.reject_symlink_components(&final_path)?;
        self.reject_symlink_components(&part_path)?;

        // Ensure parent directories exist inside root capability
        if let Some(parent) = part_path.parent() {
            if !parent.as_os_str().is_empty() {
                self.root_dir.create_dir_all(parent)?;
            }
        }

        // Open or create .part file
        let mut open_opts = cap_std::fs::OpenOptions::new();
        open_opts.read(true).write(true).create(true);
        if !resume {
            open_opts.truncate(true);
        }

        let cap_file = self.root_dir.open_with(&part_path, &open_opts)?;
        let std_file = cap_file.into_std();

        if !resume && size > 0 {
            // Attempt OS-level preallocation with fallback to set_len (§7.6)
            if preallocate_file(&std_file, size).is_err() {
                let _ = std_file.set_len(size);
            }
        }

        #[cfg(windows)]
        let reorder = if !resume && size > WINDOWS_REORDER_MIN_FILE_SIZE {
            Some(Mutex::new(SequentialWriteReorderBuffer::new(
                WINDOWS_REORDER_MAX_BYTES,
            )))
        } else {
            None
        };
        #[cfg(not(windows))]
        let reorder = None;

        let sink = LocalFileSink {
            file: std_file,
            part_path,
            final_path,
            root_dir: self.root_dir.try_clone()?,
            root_path: self.root_path.clone(),
            durability,
            reorder,
        };

        Ok(Box::new(sink))
    }

    /// Probes destination filesystem capabilities (case sensitivity, normalization, max file size).
    fn probe_fs_caps(_root_path: &Path, root_dir: &cap_std::fs::Dir) -> FsCaps {
        let probe_lower = ".pb_probe_case_test";
        let probe_upper = ".PB_PROBE_CASE_TEST";
        let mut case_sensitive = true;

        if let Ok(f) = root_dir.create(probe_lower) {
            drop(f);
            if root_dir.open(probe_upper).is_ok() {
                case_sensitive = false;
            }
            let _ = root_dir.remove_file(probe_lower);
        } else {
            #[cfg(any(windows, target_os = "macos"))]
            {
                case_sensitive = false;
            }
        }

        #[cfg(target_os = "macos")]
        let normalization_insensitive = true;
        #[cfg(not(target_os = "macos"))]
        let normalization_insensitive = false;

        FsCaps {
            max_file_size: u64::MAX,
            case_sensitive,
            normalization_insensitive,
        }
    }
}

impl StorageProvider for LocalDirStorageProvider {
    fn fs_caps(&self) -> FsCaps {
        LocalDirStorageProvider::fs_caps(self)
    }

    fn free_space(&self) -> Result<u64, StorageError> {
        LocalDirStorageProvider::free_space(self)
    }

    fn total_space(&self) -> Result<u64, StorageError> {
        LocalDirStorageProvider::total_space(self)
    }

    fn create_dir_all(&self, rel: &Path) -> Result<(), StorageError> {
        self.root_dir.create_dir_all(rel).map_err(StorageError::Io)
    }

    fn reject_symlink_components(&self, rel: &Path) -> Result<(), StorageError> {
        LocalDirStorageProvider::reject_symlink_components(self, rel)
    }

    fn path_exists(&self, rel: &Path) -> bool {
        LocalDirStorageProvider::path_exists(self, rel)
    }

    fn file_metadata(&self, rel: &Path) -> std::io::Result<FileMetadataLite> {
        let meta = LocalDirStorageProvider::symlink_metadata(self, rel)?;
        let modified = meta
            .modified()
            .ok()
            .map(cap_std::time::SystemTime::into_std);
        Ok(FileMetadataLite {
            is_file: meta.is_file(),
            len: meta.len(),
            modified,
        })
    }

    fn open_existing_file(&self, rel: &Path) -> std::io::Result<File> {
        LocalDirStorageProvider::open_existing_file(self, rel)
    }

    fn create_sink(
        &self,
        safe_rel_path: &SafeRelativePath,
        size: u64,
        resume: bool,
        durability: DurabilityMode,
    ) -> Result<Box<dyn FileSink>, StorageError> {
        LocalDirStorageProvider::create_sink(self, safe_rel_path, size, resume, durability)
    }

    #[cfg(target_os = "linux")]
    fn supports_pack_boundary_sync(&self) -> bool {
        true
    }

    #[cfg(target_os = "linux")]
    fn sync_pack_boundary(&self) -> Result<(), StorageError> {
        use std::os::unix::io::AsRawFd;
        // Open with standard O_RDONLY (cap_std::fs::Dir uses O_PATH on Linux,
        // which rejects syncfs/fsync with EBADF).
        let dir_file = File::open(&self.root_path)?;
        // SAFETY: `dir_file` is an open, valid O_RDONLY directory descriptor on Linux.
        let rc = unsafe { libc::syncfs(dir_file.as_raw_fd()) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if matches!(
                err.raw_os_error(),
                Some(libc::ENOSYS | libc::EPERM | libc::EACCES)
            ) {
                let _ = dir_file.sync_all();
                return Ok(());
            }
            return Err(StorageError::Io(err));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sanitize::TargetOsProfile;

    #[test]
    fn test_sink_abort_keep_partial_policy() {
        let temp_dir = tempfile::tempdir().unwrap();
        let provider = LocalDirStorageProvider::open(temp_dir.path()).unwrap();

        let path1 =
            SafeRelativePath::from_wire_path("deleted.part", TargetOsProfile::Unix).unwrap();
        let sink1 = provider
            .create_sink(&path1, 1024, false, DurabilityMode::Safe)
            .unwrap();
        let part_file1 = temp_dir.path().join("deleted.part.pbpart");
        assert!(part_file1.exists());
        sink1.abort(false).unwrap();
        assert!(
            !part_file1.exists(),
            "part file must be removed when keep_partial is false"
        );

        let path2 = SafeRelativePath::from_wire_path("kept.part", TargetOsProfile::Unix).unwrap();
        let sink2 = provider
            .create_sink(&path2, 1024, false, DurabilityMode::Safe)
            .unwrap();
        let part_file2 = temp_dir.path().join("kept.part.pbpart");
        assert!(part_file2.exists());
        sink2.abort(true).unwrap();
        assert!(
            part_file2.exists(),
            "part file must be retained when keep_partial is true"
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_raw_fd_file_sink() {
        use std::os::unix::io::IntoRawFd;
        let temp_file = tempfile::NamedTempFile::new().unwrap();
        let file_path = temp_file.path().to_path_buf();
        let file = temp_file.reopen().unwrap();
        let raw_fd = file.into_raw_fd();

        let finalized_path = file_path.clone();
        // SAFETY: `raw_fd` is uniquely owned from `into_raw_fd`.
        let sink = unsafe {
            RawFdFileSink::from_raw_fd(
                raw_fd,
                DurabilityMode::Safe,
                Box::new(move || Ok(finalized_path)),
            )
        };

        sink.write_at(0, b"AndroidMediaStoreSinkTest").unwrap();
        let mut read_buf = [0u8; 25];
        sink.read_at(0, &mut read_buf).unwrap();
        assert_eq!(&read_buf, b"AndroidMediaStoreSinkTest");

        sink.sync_data().unwrap();
        let fin = Box::new(sink).finalize(None, false).unwrap();
        assert_eq!(fin, file_path);
    }

    #[test]
    fn test_provider_free_space_and_caps() {
        let temp_dir = tempfile::tempdir().unwrap();
        let provider = LocalDirStorageProvider::open(temp_dir.path()).unwrap();

        let free = provider.free_space().unwrap();
        assert!(free > 0, "free space must be > 0");

        let caps = provider.fs_caps();
        assert_eq!(caps.max_file_size, u64::MAX);
    }

    #[test]
    fn test_overwrite_abort_preserves_original_until_finalize() {
        let temp_dir = tempfile::tempdir().unwrap();
        let provider = LocalDirStorageProvider::open(temp_dir.path()).unwrap();
        let target_file = temp_dir.path().join("report.pdf");
        let part_file = temp_dir.path().join("report.pdf.pbpart");
        std::fs::write(&target_file, b"original-v1").unwrap();

        let rel = SafeRelativePath::from_wire_path("report.pdf", TargetOsProfile::Unix).unwrap();

        // 1. Pause/cancel keeping partial must leave original untouched and keep .pbpart
        let sink_keep = provider
            .create_sink(&rel, 11, false, DurabilityMode::Safe)
            .unwrap();
        sink_keep.write_at(0, b"partial-v2!").unwrap();
        sink_keep.abort(true).unwrap();
        assert_eq!(std::fs::read(&target_file).unwrap(), b"original-v1");
        assert!(part_file.exists());

        // 2. Cancel & delete partial must delete .pbpart while keeping original intact
        let sink_del = provider
            .create_sink(&rel, 11, false, DurabilityMode::Safe)
            .unwrap();
        sink_del.write_at(0, b"partial-v3!").unwrap();
        sink_del.abort(false).unwrap();
        assert_eq!(std::fs::read(&target_file).unwrap(), b"original-v1");
        assert!(!part_file.exists());

        // 3. Finalize replaces original atomically and removes .pbpart
        let sink_fin = provider
            .create_sink(&rel, 11, false, DurabilityMode::Safe)
            .unwrap();
        sink_fin.write_at(0, b"verified-v4").unwrap();
        sink_fin.finalize(None, false).unwrap();
        assert_eq!(std::fs::read(&target_file).unwrap(), b"verified-v4");
        assert!(!part_file.exists());
    }
}

#[cfg(test)]
mod prealloc_and_reorder_tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn test_preallocate_file_sets_exact_len_and_allows_positional_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prealloc.pbpart");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        let target_len = 2 * 1024 * 1024;
        preallocate_file(&file, target_len).unwrap();
        let meta = file.metadata().unwrap();
        assert_eq!(meta.len(), target_len);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use std::os::unix::fs::MetadataExt;
            let allocated = meta.blocks().saturating_mul(512);
            assert!(
                allocated >= target_len,
                "expected physical block preallocation >= {target_len}, got {allocated}"
            );
        }
    }

    #[test]
    fn test_reorder_buffer_drains_out_of_order_writes_strictly_sequentially() {
        fn push(
            writes: &mut Vec<(u64, Vec<u8>)>,
            off: u64,
            data: &[u8],
        ) -> Result<(), StorageError> {
            writes.push((off, data.to_vec()));
            Ok(())
        }

        let mut buf = SequentialWriteReorderBuffer::new(64);
        let mut writes: Vec<(u64, Vec<u8>)> = Vec::new();

        // Segments 3, 1, 2 arrive before 0
        assert!(buf
            .write_at(24, &[3u8; 8], |o, d| push(&mut writes, o, d))
            .unwrap()
            .is_empty());
        assert!(buf
            .write_at(8, &[1u8; 8], |o, d| push(&mut writes, o, d))
            .unwrap()
            .is_empty());
        assert!(buf
            .write_at(16, &[2u8; 8], |o, d| push(&mut writes, o, d))
            .unwrap()
            .is_empty());
        assert!(
            writes.is_empty(),
            "No out-of-order writes should jump ahead of VDL=0"
        );
        assert_eq!(buf.buffered_bytes, 24);

        // Segment 0 arrives -> drains 0, 8, 16, 24 in strict ascending order
        let emitted = buf
            .write_at(0, &[0u8; 8], |o, d| push(&mut writes, o, d))
            .unwrap();
        assert_eq!(emitted, vec![(0, 8), (8, 8), (16, 8), (24, 8)]);
        let offsets: Vec<u64> = writes.iter().map(|(o, _)| *o).collect();
        assert_eq!(offsets, vec![0, 8, 16, 24]);
        assert_eq!(buf.frontier, 32);
        assert_eq!(buf.buffered_bytes, 0);
        assert!(buf.pending.is_empty());
    }

    #[test]
    fn test_reorder_buffer_enforces_hard_cap_by_evicting_lowest_offset() {
        let mut buf = SequentialWriteReorderBuffer::new(16);
        let mut writes: Vec<u64> = Vec::new();

        // Buffer 8..16 and 16..24 (16 bytes total == cap)
        assert!(buf
            .write_at(8, &[1u8; 8], |o, _| {
                writes.push(o);
                Ok(())
            })
            .unwrap()
            .is_empty());
        assert!(buf
            .write_at(16, &[2u8; 8], |o, _| {
                writes.push(o);
                Ok(())
            })
            .unwrap()
            .is_empty());
        assert!(writes.is_empty());

        // Adding 24..32 exceeds cap (24 > 16) -> evicts lowest (8) and cascades contiguous 16 & 24!
        let emitted = buf
            .write_at(24, &[3u8; 8], |o, _| {
                writes.push(o);
                Ok(())
            })
            .unwrap();
        assert_eq!(emitted, vec![(8, 8), (16, 8), (24, 8)]);
        assert_eq!(writes, vec![8, 16, 24]);
        assert!(buf.buffered_bytes <= 16);
        assert!(buf.pending.is_empty());
    }

    #[test]
    fn test_reorder_buffer_preserves_last_writer_wins_on_overlaps_and_retries() {
        fn apply_to(disk: &mut [u8], off: u64, data: &[u8]) -> Result<(), StorageError> {
            let start = off as usize;
            disk[start..start + data.len()].copy_from_slice(data);
            Ok(())
        }

        let mut disk = vec![0u8; 32];
        let mut buf = SequentialWriteReorderBuffer::new(64);

        // Initial segment at 8..16, then exact-length retry overwrites it in RAM
        assert!(buf
            .write_at(8, &[1u8; 8], |o, d| apply_to(&mut disk, o, d))
            .unwrap()
            .is_empty());
        assert!(buf
            .write_at(8, &[9u8; 8], |o, d| apply_to(&mut disk, o, d))
            .unwrap()
            .is_empty());
        assert_eq!(disk, vec![0u8; 32]);

        // Partial overlap at 10..12 must overwrite bytes 10..12 while preserving 8..10 and 12..16
        let _ = buf
            .write_at(10, &[7u8; 2], |o, d| apply_to(&mut disk, o, d))
            .unwrap();
        let _ = buf
            .write_at(0, &[5u8; 8], |o, d| apply_to(&mut disk, o, d))
            .unwrap();
        let _ = buf.flush_all(|o, d| apply_to(&mut disk, o, d)).unwrap();

        assert_eq!(&disk[0..8], &[5u8; 8]);
        assert_eq!(&disk[8..10], &[9u8; 2]);
        assert_eq!(&disk[10..12], &[7u8; 2]);
        assert_eq!(&disk[12..16], &[9u8; 4]);
    }

    #[test]
    fn test_local_file_sink_reorder_concurrent_writes_read_and_finalize() {
        let dir = tempfile::tempdir().unwrap();
        let cap_dir =
            cap_std::fs::Dir::open_ambient_dir(dir.path(), cap_std::ambient_authority()).unwrap();
        let part_path = PathBuf::from("big.bin.pbpart");
        let final_path = PathBuf::from("big.bin");

        let mut open_opts = cap_std::fs::OpenOptions::new();
        open_opts.read(true).write(true).create(true).truncate(true);
        let std_file = cap_dir
            .open_with(&part_path, &open_opts)
            .unwrap()
            .into_std();
        let total_size = 16 * 1024u64;
        preallocate_file(&std_file, total_size).unwrap();

        let sink = Arc::new(LocalFileSink {
            file: std_file,
            part_path,
            final_path: final_path.clone(),
            root_dir: cap_dir.try_clone().unwrap(),
            root_path: dir.path().to_path_buf(),
            durability: DurabilityMode::Fast,
            reorder: Some(Mutex::new(SequentialWriteReorderBuffer::new(4096))),
        });

        // Write 16 chunks of 1 KiB concurrently in reverse/shuffled order from 4 threads
        let mut handles = Vec::new();
        for t in 0..4usize {
            let s = Arc::clone(&sink);
            handles.push(std::thread::spawn(move || {
                for step in (0..4usize).rev() {
                    let idx = step * 4 + t;
                    let payload = vec![(idx as u8).wrapping_add(1); 1024];
                    s.write_at((idx as u64) * 1024, &payload).unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        // sync_committed_data must succeed without error; read_at must auto-flush any buffered tail
        sink.sync_committed_data().unwrap();
        let mut verify = vec![0u8; 1024];
        for idx in 0..16usize {
            let n = sink.read_at((idx as u64) * 1024, &mut verify).unwrap();
            assert_eq!(n, 1024);
            assert!(verify.iter().all(|&b| b == (idx as u8).wrapping_add(1)));
        }

        let owned = Arc::try_unwrap(sink).ok().expect("unique sink");
        let out_path = Box::new(owned).finalize(None, false).unwrap();
        let bytes = std::fs::read(&out_path).unwrap();
        assert_eq!(bytes.len(), total_size as usize);
        for idx in 0..16usize {
            let slice = &bytes[idx * 1024..(idx + 1) * 1024];
            assert!(slice.iter().all(|&b| b == (idx as u8).wrapping_add(1)));
        }
    }

    #[test]
    fn test_local_file_sink_reorder_abort_keep_partial_flushes_buffered_tail() {
        let dir = tempfile::tempdir().unwrap();
        let cap_dir =
            cap_std::fs::Dir::open_ambient_dir(dir.path(), cap_std::ambient_authority()).unwrap();

        // keep_partial = true must flush out-of-order buffered bytes before closing
        let part_keep = PathBuf::from("keep.bin.pbpart");
        let mut open_opts = cap_std::fs::OpenOptions::new();
        open_opts.read(true).write(true).create(true).truncate(true);
        let f_keep = cap_dir
            .open_with(&part_keep, &open_opts)
            .unwrap()
            .into_std();
        preallocate_file(&f_keep, 8192).unwrap();

        let sink_keep = Box::new(LocalFileSink {
            file: f_keep,
            part_path: part_keep.clone(),
            final_path: PathBuf::from("keep.bin"),
            root_dir: cap_dir.try_clone().unwrap(),
            root_path: dir.path().to_path_buf(),
            durability: DurabilityMode::Safe,
            reorder: Some(Mutex::new(SequentialWriteReorderBuffer::new(4096))),
        });
        // Write only offset 4096 (ahead of VDL=0), so it stays buffered in RAM until abort(true)
        let tracked = sink_keep.write_at_tracked(4096, &[0x5Au8; 1024]).unwrap();
        assert!(tracked.is_empty());
        sink_keep.abort(true).unwrap();

        let on_disk = std::fs::read(dir.path().join(&part_keep)).unwrap();
        assert_eq!(&on_disk[4096..5120], &[0x5Au8; 1024]);

        // keep_partial = false must delete .pbpart cleanly
        let part_drop = PathBuf::from("drop.bin.pbpart");
        let f_drop = cap_dir
            .open_with(&part_drop, &open_opts)
            .unwrap()
            .into_std();
        preallocate_file(&f_drop, 8192).unwrap();
        let sink_drop = Box::new(LocalFileSink {
            file: f_drop,
            part_path: part_drop.clone(),
            final_path: PathBuf::from("drop.bin"),
            root_dir: cap_dir,
            root_path: dir.path().to_path_buf(),
            durability: DurabilityMode::Safe,
            reorder: Some(Mutex::new(SequentialWriteReorderBuffer::new(4096))),
        });
        let _ = sink_drop.write_at_tracked(4096, &[0xAAu8; 1024]).unwrap();
        sink_drop.abort(false).unwrap();
        assert!(!dir.path().join(&part_drop).exists());
    }
}
