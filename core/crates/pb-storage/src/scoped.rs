// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Virtual Scoped Storage provider for Android `MediaStore.Downloads` and SAF trees (Phase 8 Step B3).
//!
//! Keeps `pb-storage` 100% platform-neutral and zero-JNI while allowing platform FFI layers
//! (such as Android's `AndroidStorageBridge` via JNI) or test harnesses to supply zero-copy
//! detached file descriptors wrapped in [`crate::sink::RawFdFileSink`].

use std::fs::File;
use std::path::Path;
#[cfg(any(unix, test))]
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

use pb_proto::messages::FsCaps;

use crate::error::StorageError;
use crate::sanitize::SafeRelativePath;
use crate::sink::{
    DurabilityMode, FileMetadataLite, FileSink, LocalDirStorageProvider, StorageProvider,
};

/// Virtual root prefix for Android `MediaStore.Downloads` destinations.
pub const MEDIASTORE_SCHEME_PREFIX: &str = "mediastore://";
/// Virtual root prefix for Android SAF (`ACTION_OPEN_DOCUMENT_TREE`) destinations.
pub const CONTENT_URI_SCHEME_PREFIX: &str = "content://";

/// Returns `true` when `path` identifies a virtual Scoped Storage root URI
/// (`mediastore://...` or `content://...`) rather than a direct POSIX filesystem path.
#[must_use]
pub fn is_scoped_storage_root(path: &Path) -> bool {
    path.to_str().is_some_and(is_scoped_storage_uri_str)
}

/// String-slice variant of [`is_scoped_storage_root`].
#[must_use]
pub fn is_scoped_storage_uri_str(s: &str) -> bool {
    let trimmed = s.trim();
    trimmed.starts_with(MEDIASTORE_SCHEME_PREFIX) || trimmed.starts_with(CONTENT_URI_SCHEME_PREFIX)
}

/// Opened zero-copy file descriptor returned by a [`ScopedStorageBackend`].
#[derive(Clone, Debug)]
pub struct ScopedOpenedSink {
    /// Owned POSIX raw file descriptor (`ParcelFileDescriptor.detachFd()` on Android).
    pub fd: i32,
    /// Opaque backend token identifying the pending MediaStore URI or SAF `.pbpart` document.
    pub token: String,
}

/// Summary of an incomplete partial transfer stored under a Scoped Storage root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopedPartialEntry {
    /// Relative partial name (e.g. `movie.mp4.part` or `sub/clip.mkv.part`).
    pub file_name: String,
    /// Bytes currently written on disk.
    pub bytes_on_disk: u64,
    /// Last modification timestamp in seconds since UNIX epoch.
    pub modified_unix_secs: u64,
}

/// Platform backend interface bridging Scoped Storage roots to detached raw file descriptors.
pub trait ScopedStorageBackend: Send + Sync {
    /// Returns available free space in bytes for `root_uri`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    fn free_space(&self, root_uri: &str) -> Result<u64, StorageError>;

    /// Returns total storage capacity in bytes for `root_uri`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    fn total_space(&self, root_uri: &str) -> Result<u64, StorageError>;

    /// Ensures relative directory `rel_dir` exists beneath `root_uri`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    fn ensure_dir(&self, root_uri: &str, rel_dir: &str) -> Result<(), StorageError>;

    /// Queries metadata for a completed entry at `rel_path` beneath `root_uri`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on backend error.
    fn file_metadata(
        &self,
        root_uri: &str,
        rel_path: &str,
    ) -> Result<Option<FileMetadataLite>, StorageError>;

    /// Opens an existing pending/partial file (`rel_part_path`, e.g. `foo.bin.part`) for read-only
    /// BLAKE3 segment verification during crash resume, returning an owned detached FD if present.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on backend error.
    fn open_existing_part_fd(
        &self,
        root_uri: &str,
        rel_part_path: &str,
    ) -> Result<Option<i32>, StorageError>;

    /// Allocates or re-opens a writable pending file under `root_uri` at `rel_path` and returns
    /// an owned detached FD + opaque completion token.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    fn open_sink_fd(
        &self,
        root_uri: &str,
        rel_path: &str,
        size: u64,
        resume: bool,
    ) -> Result<ScopedOpenedSink, StorageError>;

    /// Atomically publishes a completed sink (clears `IS_PENDING = 0` or renames `.pbpart`).
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    fn finalize_sink(&self, token: &str, mtime_ns: Option<i64>) -> Result<String, StorageError>;

    /// Aborts a sink, deleting the pending entry unless `keep_partial` is `true`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    fn abort_sink(&self, token: &str, keep_partial: bool) -> Result<(), StorageError>;

    /// Lists retained partial transfers under `root_uri`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    fn list_partials(&self, root_uri: &str) -> Result<Vec<ScopedPartialEntry>, StorageError>;

    /// Permanently removes a retained partial transfer under `root_uri`.
    ///
    /// # Errors
    /// Returns `StorageError::Io` on failure.
    fn delete_partial(&self, root_uri: &str, part_name: &str) -> Result<(), StorageError>;
}

static SCOPED_BACKEND: OnceLock<RwLock<Option<Arc<dyn ScopedStorageBackend>>>> = OnceLock::new();

fn backend_slot() -> &'static RwLock<Option<Arc<dyn ScopedStorageBackend>>> {
    SCOPED_BACKEND.get_or_init(|| RwLock::new(None))
}

/// Registers the process-wide [`ScopedStorageBackend`] (called by Android JNI init or tests).
pub fn register_scoped_storage_backend(backend: Arc<dyn ScopedStorageBackend>) {
    if let Ok(mut guard) = backend_slot().write() {
        *guard = Some(backend);
    }
}

/// Clears the active [`ScopedStorageBackend`] (primarily for test teardown).
pub fn clear_scoped_storage_backend() {
    if let Ok(mut guard) = backend_slot().write() {
        *guard = None;
    }
}

/// Returns the currently registered [`ScopedStorageBackend`], if any.
#[must_use]
pub fn active_scoped_storage_backend() -> Option<Arc<dyn ScopedStorageBackend>> {
    backend_slot().read().ok().and_then(|g| g.clone())
}

fn normalize_rel_str(rel: &Path) -> String {
    rel.components()
        .filter_map(|c| match c {
            std::path::Component::Normal(os) => os.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// [`StorageProvider`] backed by a [`ScopedStorageBackend`] and zero-copy [`crate::sink::RawFdFileSink`].
pub struct ScopedStorageProvider {
    root_uri: String,
    backend: Arc<dyn ScopedStorageBackend>,
    caps: FsCaps,
}

impl ScopedStorageProvider {
    /// Opens a [`ScopedStorageProvider`] for `root_uri` using the supplied backend.
    #[must_use]
    pub fn new(root_uri: String, backend: Arc<dyn ScopedStorageBackend>) -> Self {
        Self {
            root_uri,
            backend,
            caps: FsCaps {
                max_file_size: u64::MAX,
                // Android shared storage (FUSE / sdcardfs / exFAT) is case-insensitive.
                case_sensitive: false,
                normalization_insensitive: false,
            },
        }
    }

    /// Opens a [`ScopedStorageProvider`] using the globally registered backend.
    ///
    /// # Errors
    /// Returns `StorageError::Io` if no backend is registered.
    pub fn open_registered(root_uri: &str) -> Result<Self, StorageError> {
        let backend = active_scoped_storage_backend().ok_or_else(|| {
            StorageError::Io(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "Android Scoped Storage bridge is not registered",
            ))
        })?;
        Ok(Self::new(root_uri.to_string(), backend))
    }

    /// Returns the virtual root URI.
    #[must_use]
    pub fn root_uri(&self) -> &str {
        &self.root_uri
    }
}

impl StorageProvider for ScopedStorageProvider {
    fn fs_caps(&self) -> FsCaps {
        self.caps.clone()
    }

    fn free_space(&self) -> Result<u64, StorageError> {
        self.backend.free_space(&self.root_uri)
    }

    fn total_space(&self) -> Result<u64, StorageError> {
        self.backend.total_space(&self.root_uri)
    }

    fn create_dir_all(&self, rel: &Path) -> Result<(), StorageError> {
        let rel_str = normalize_rel_str(rel);
        if rel_str.is_empty() {
            return Ok(());
        }
        self.backend.ensure_dir(&self.root_uri, &rel_str)
    }

    fn reject_symlink_components(&self, _rel: &Path) -> Result<(), StorageError> {
        // Virtual MediaStore / SAF providers do not expose POSIX symlinks.
        Ok(())
    }

    fn path_exists(&self, rel: &Path) -> bool {
        let rel_str = normalize_rel_str(rel);
        if rel_str.is_empty() {
            return false;
        }
        matches!(
            self.backend.file_metadata(&self.root_uri, &rel_str),
            Ok(Some(_))
        )
    }

    fn file_metadata(&self, rel: &Path) -> std::io::Result<FileMetadataLite> {
        let rel_str = normalize_rel_str(rel);
        match self.backend.file_metadata(&self.root_uri, &rel_str) {
            Ok(Some(meta)) => Ok(meta),
            Ok(None) => Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "scoped storage entry not found",
            )),
            Err(StorageError::Io(io_err)) => Err(io_err),
            Err(other) => Err(std::io::Error::other(other.to_string())),
        }
    }

    fn open_existing_file(&self, rel: &Path) -> std::io::Result<File> {
        #[cfg(unix)]
        {
            use std::os::unix::io::FromRawFd;
            let rel_str = normalize_rel_str(rel);
            match self.backend.open_existing_part_fd(&self.root_uri, &rel_str) {
                Ok(Some(fd)) if fd >= 0 => {
                    // SAFETY: The backend detached and transferred exclusive ownership of `fd`.
                    Ok(unsafe { File::from_raw_fd(fd) })
                }
                Ok(_) => Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "scoped partial file not found",
                )),
                Err(StorageError::Io(io_err)) => Err(io_err),
                Err(other) => Err(std::io::Error::other(other.to_string())),
            }
        }
        #[cfg(not(unix))]
        {
            let _ = rel;
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "raw FD scoped storage requires Unix",
            ))
        }
    }

    fn create_sink(
        &self,
        safe_rel_path: &SafeRelativePath,
        size: u64,
        resume: bool,
        durability: DurabilityMode,
    ) -> Result<Box<dyn FileSink>, StorageError> {
        #[cfg(unix)]
        {
            let rel_str = normalize_rel_str(safe_rel_path.as_path());
            let opened = self
                .backend
                .open_sink_fd(&self.root_uri, &rel_str, size, resume)?;
            if opened.fd < 0 {
                return Err(StorageError::Io(std::io::Error::other(
                    "scoped storage backend returned invalid negative FD",
                )));
            }

            let backend_fin = Arc::clone(&self.backend);
            let token_fin = opened.token.clone();
            let finalize_cb = Box::new(move |mtime_ns: Option<i64>| {
                let final_uri = backend_fin.finalize_sink(&token_fin, mtime_ns)?;
                Ok(PathBuf::from(final_uri))
            });

            let backend_abort = Arc::clone(&self.backend);
            let token_abort = opened.token;
            let abort_cb = Box::new(move |keep_partial: bool| {
                backend_abort.abort_sink(&token_abort, keep_partial)
            });

            // Preallocate full file size up front on new sinks so Android FUSE avoids
            // out-of-order sparse-file stalls at finalize and `verify_resume_bitmap`
            // sees the exact expected file length on resume.
            if !resume && size > 0 {
                use std::os::unix::io::{FromRawFd, IntoRawFd};
                // SAFETY: Temporarily wrap `opened.fd` to preallocate, then release ownership
                // back to `RawFdFileSink` via `into_raw_fd()` without closing.
                let file = unsafe { File::from_raw_fd(opened.fd) };
                let _ = fs2::FileExt::allocate(&file, size);
                let set_res = file.set_len(size);
                let raw_fd = file.into_raw_fd();
                if let Err(io_err) = set_res {
                    // Close the FD cleanly on failure.
                    let _ = unsafe { File::from_raw_fd(raw_fd) };
                    return Err(StorageError::Io(io_err));
                }
                // SAFETY: `raw_fd` is still exclusively owned and valid.
                let sink = unsafe {
                    crate::sink::RawFdFileSink::from_raw_fd_with_callbacks(
                        raw_fd,
                        durability,
                        finalize_cb,
                        Some(abort_cb),
                    )
                };
                return Ok(Box::new(sink));
            }

            // SAFETY: The backend transferred exclusive ownership of `opened.fd` via `detachFd()`.
            let sink = unsafe {
                crate::sink::RawFdFileSink::from_raw_fd_with_callbacks(
                    opened.fd,
                    durability,
                    finalize_cb,
                    Some(abort_cb),
                )
            };
            Ok(Box::new(sink))
        }
        #[cfg(not(unix))]
        {
            let _ = (safe_rel_path, size, resume, durability);
            Err(StorageError::Io(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "ScopedStorageProvider requires Unix raw file descriptors",
            )))
        }
    }
}

/// Opens the appropriate [`StorageProvider`] for `dest_dir` — either [`ScopedStorageProvider`]
/// for `mediastore://` / `content://` virtual roots or [`LocalDirStorageProvider`] for POSIX paths.
///
/// # Errors
/// Returns `StorageError::Io` if the destination cannot be opened or the scoped bridge is missing.
pub fn open_storage_provider(dest_dir: &Path) -> Result<Arc<dyn StorageProvider>, StorageError> {
    if is_scoped_storage_root(dest_dir) {
        let uri = dest_dir.to_str().ok_or_else(|| {
            StorageError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "non-UTF-8 scoped storage root URI",
            ))
        })?;
        Ok(Arc::new(ScopedStorageProvider::open_registered(uri)?))
    } else {
        Ok(Arc::new(LocalDirStorageProvider::open(dest_dir)?))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::sanitize::TargetOsProfile;
    use std::collections::HashMap;
    use std::os::unix::io::IntoRawFd;
    use std::sync::Mutex;

    struct MockScopedBackend {
        root: PathBuf,
        tokens: Mutex<HashMap<String, (PathBuf, PathBuf)>>,
        next_id: Mutex<u64>,
    }

    impl MockScopedBackend {
        fn new(root: PathBuf) -> Self {
            Self {
                root,
                tokens: Mutex::new(HashMap::new()),
                next_id: Mutex::new(1),
            }
        }
    }

    impl ScopedStorageBackend for MockScopedBackend {
        fn free_space(&self, _root_uri: &str) -> Result<u64, StorageError> {
            fs2::available_space(&self.root).map_err(StorageError::Io)
        }

        fn total_space(&self, _root_uri: &str) -> Result<u64, StorageError> {
            fs2::total_space(&self.root).map_err(StorageError::Io)
        }

        fn ensure_dir(&self, _root_uri: &str, rel_dir: &str) -> Result<(), StorageError> {
            std::fs::create_dir_all(self.root.join(rel_dir)).map_err(StorageError::Io)
        }

        fn file_metadata(
            &self,
            _root_uri: &str,
            rel_path: &str,
        ) -> Result<Option<FileMetadataLite>, StorageError> {
            let p = self.root.join(rel_path);
            match std::fs::metadata(&p) {
                Ok(m) => Ok(Some(FileMetadataLite {
                    is_file: m.is_file(),
                    len: m.len(),
                    modified: m.modified().ok(),
                })),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(StorageError::Io(e)),
            }
        }

        fn open_existing_part_fd(
            &self,
            _root_uri: &str,
            rel_part_path: &str,
        ) -> Result<Option<i32>, StorageError> {
            let p = self.root.join(rel_part_path);
            match File::open(&p) {
                Ok(f) => Ok(Some(f.into_raw_fd())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(StorageError::Io(e)),
            }
        }

        fn open_sink_fd(
            &self,
            _root_uri: &str,
            rel_path: &str,
            size: u64,
            resume: bool,
        ) -> Result<ScopedOpenedSink, StorageError> {
            let final_p = self.root.join(rel_path);
            let part_p = self.root.join(format!("{rel_path}.part"));
            if let Some(parent) = part_p.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true).write(true).create(true);
            if !resume {
                opts.truncate(true);
            }
            let file = opts.open(&part_p)?;
            if !resume && size > 0 {
                let _ = file.set_len(size);
            }
            let fd = file.into_raw_fd();
            let mut id_g = self.next_id.lock().unwrap();
            let tok = format!("tok-{}", *id_g);
            *id_g += 1;
            self.tokens
                .lock()
                .unwrap()
                .insert(tok.clone(), (part_p, final_p));
            Ok(ScopedOpenedSink { fd, token: tok })
        }

        fn finalize_sink(
            &self,
            token: &str,
            _mtime_ns: Option<i64>,
        ) -> Result<String, StorageError> {
            let (part_p, final_p) = self
                .tokens
                .lock()
                .unwrap()
                .remove(token)
                .ok_or_else(|| StorageError::Io(std::io::Error::other("unknown token")))?;
            std::fs::rename(&part_p, &final_p)?;
            Ok(final_p.to_string_lossy().into_owned())
        }

        fn abort_sink(&self, token: &str, keep_partial: bool) -> Result<(), StorageError> {
            if let Some((part_p, _)) = self.tokens.lock().unwrap().remove(token) {
                if !keep_partial {
                    let _ = std::fs::remove_file(&part_p);
                }
            }
            Ok(())
        }

        fn list_partials(&self, _root_uri: &str) -> Result<Vec<ScopedPartialEntry>, StorageError> {
            let mut out = Vec::new();
            for entry in std::fs::read_dir(&self.root)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.ends_with(".part") {
                    let meta = entry.metadata()?;
                    out.push(ScopedPartialEntry {
                        file_name: name,
                        bytes_on_disk: meta.len(),
                        modified_unix_secs: 0,
                    });
                }
            }
            Ok(out)
        }

        fn delete_partial(&self, _root_uri: &str, part_name: &str) -> Result<(), StorageError> {
            let _ = std::fs::remove_file(self.root.join(part_name));
            Ok(())
        }
    }

    #[test]
    fn test_scoped_storage_provider_write_finalize_and_abort_policies() {
        let tmp = tempfile::tempdir().unwrap();
        let backend = Arc::new(MockScopedBackend::new(tmp.path().to_path_buf()));
        let prov = ScopedStorageProvider::new(
            "mediastore://Download/PeerBolt".to_string(),
            backend.clone(),
        );

        assert!(is_scoped_storage_root(Path::new(
            "mediastore://Download/PeerBolt"
        )));
        assert!(is_scoped_storage_root(Path::new(
            "content://com.android.externalstorage.documents/tree/primary%3ADocuments"
        )));
        assert!(!is_scoped_storage_root(Path::new(
            "/storage/emulated/0/Download/PeerBolt"
        )));

        // 1. Write & finalize nested file via zero-copy RawFdFileSink
        let rel =
            SafeRelativePath::from_wire_path("photos/shot.jpg", TargetOsProfile::Unix).unwrap();
        let sink = prov
            .create_sink(&rel, 10, false, DurabilityMode::Safe)
            .unwrap();
        sink.write_at(0, b"0123456789").unwrap();
        let final_path = sink.finalize(None, false).unwrap();
        assert_eq!(std::fs::read(&final_path).unwrap(), b"0123456789");
        assert!(prov.path_exists(Path::new("photos/shot.jpg")));
        assert_eq!(
            prov.file_metadata(Path::new("photos/shot.jpg"))
                .unwrap()
                .len(),
            10
        );

        // 2. Abort with keep_partial=false deletes .part
        let del_rel = SafeRelativePath::from_wire_path("drop.bin", TargetOsProfile::Unix).unwrap();
        let del_sink = prov
            .create_sink(&del_rel, 8, false, DurabilityMode::Safe)
            .unwrap();
        del_sink.write_at(0, b"abcdefgh").unwrap();
        del_sink.abort(false).unwrap();
        assert!(!tmp.path().join("drop.bin.part").exists());

        // 3. Abort with keep_partial=true retains .part and surfaces via list_partials + delete_partial
        let keep_rel = SafeRelativePath::from_wire_path("keep.bin", TargetOsProfile::Unix).unwrap();
        let keep_sink = prov
            .create_sink(&keep_rel, 8, false, DurabilityMode::Safe)
            .unwrap();
        keep_sink.write_at(0, b"12345678").unwrap();
        keep_sink.abort(true).unwrap();
        let partials = backend
            .list_partials("mediastore://Download/PeerBolt")
            .unwrap();
        assert_eq!(partials.len(), 1);
        assert_eq!(partials[0].file_name, "keep.bin.part");
        backend
            .delete_partial("mediastore://Download/PeerBolt", "keep.bin.part")
            .unwrap();
        assert!(backend
            .list_partials("mediastore://Download/PeerBolt")
            .unwrap()
            .is_empty());
    }
}
