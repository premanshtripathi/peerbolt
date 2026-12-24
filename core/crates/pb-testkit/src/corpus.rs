// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Corpus generators and directory integrity verification (§11.2).
//!
//! Provides deterministic file and tree generators for test corpora:
//! - `generate_small_file_tree`: Generates nested directories and small files (< 1 MiB) for pack-lane testing.
//! - `generate_large_file`: High-throughput pseudo-random buffer writer for multi-segment large files.
//! - `verify_directories_match`: Recursive tree comparison checking relative paths, exact byte sizes, and BLAKE3 hashes.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

/// Statistics returned by `verify_directories_match`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CorpusVerifyStats {
    /// Number of non-ignored files compared.
    pub file_count: usize,
    /// Number of directories traversed.
    pub dir_count: usize,
    /// Total bytes verified.
    pub total_bytes: u64,
}

/// Checks whether a given file name should be ignored during corpus verification.
pub fn is_file_ignored(name: &str) -> bool {
    name.starts_with('.')
        || name.ends_with(".pbpart")
        || pb_storage::source::is_ignored_filename(name)
}

/// Deterministically generates nested directories and small files (< 1 MiB) for pack-lane testing (Corpus C1/C2).
pub fn generate_small_file_tree(
    root: &Path,
    num_files: usize,
    max_depth: usize,
    avg_size: usize,
) -> std::io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(root)?;
    let mut created = Vec::with_capacity(num_files);
    let depth_limit = max_depth.max(1);

    for i in 0..num_files {
        let depth = i % depth_limit;
        let mut cur_dir = root.to_path_buf();
        for d in 0..depth {
            let dir_name = format!("sub_{}_{}", d, (i / (d + 1)) % 4);
            cur_dir = cur_dir.join(dir_name);
        }
        std::fs::create_dir_all(&cur_dir)?;

        let file_name = format!("file_{:04}.dat", i);
        let file_path = cur_dir.join(file_name);

        let size = if avg_size == 0 {
            64
        } else {
            let delta = (i * 7919) % (avg_size.max(2));
            let s = (avg_size / 2) + delta;
            s.clamp(16, 1_048_575) // strictly < 1 MiB for pack lane
        };

        let mut buf = Vec::with_capacity(size);
        let mut state = (i as u64).wrapping_mul(0x517cc1b727220a95).wrapping_add(1);
        for _ in 0..(size / 8) {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            buf.extend_from_slice(&state.to_le_bytes());
        }
        while buf.len() < size {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            buf.push((state & 0xff) as u8);
        }

        std::fs::write(&file_path, &buf)?;
        created.push(file_path);
    }

    Ok(created)
}

/// High-throughput deterministic pseudo-random buffer writer for multi-segment large files (Corpus C4).
pub fn generate_large_file(path: &Path, size_bytes: u64, seed: u64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let chunk_size = 1024 * 1024;
    let mut chunk = vec![0u8; chunk_size];
    let mut state = seed.wrapping_mul(0x9e3779b97f4a7c15).wrapping_add(1);
    for b in chunk.as_chunks_mut::<8>().0 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        b.copy_from_slice(&state.to_le_bytes());
    }

    let file = File::create(path)?;
    let mut writer = std::io::BufWriter::with_capacity(chunk_size, file);
    let mut written = 0u64;

    while written + (chunk_size as u64) <= size_bytes {
        let offset_bytes = written.to_le_bytes();
        chunk[..8].copy_from_slice(&offset_bytes);
        writer.write_all(&chunk)?;
        written += chunk_size as u64;
    }

    if written < size_bytes {
        let rem = (size_bytes - written) as usize;
        let offset_bytes = written.to_le_bytes();
        chunk[..8].copy_from_slice(&offset_bytes);
        writer.write_all(&chunk[..rem])?;
    }

    writer.flush()?;
    Ok(())
}

/// Recursively scans a directory collecting relative paths, sizes, and BLAKE3 hashes of non-ignored files.
fn collect_tree_hashes(
    root: &Path,
    current: &Path,
    out: &mut BTreeMap<PathBuf, (u64, [u8; 32])>,
    dir_count: &mut usize,
) -> Result<(), String> {
    let entries = std::fs::read_dir(current)
        .map_err(|e| format!("Failed to read dir {:?}: {}", current, e))?;

    for entry in entries {
        let entry = entry.map_err(|e| format!("Dir entry error in {:?}: {}", current, e))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();

        if is_file_ignored(&name) {
            continue;
        }

        let file_type = entry
            .file_type()
            .map_err(|e| format!("Failed to query file type for {:?}: {}", path, e))?;

        if file_type.is_dir() {
            *dir_count += 1;
            collect_tree_hashes(root, &path, out, dir_count)?;
        } else if file_type.is_file() {
            let rel_path = path
                .strip_prefix(root)
                .map_err(|e| format!("Prefix strip error for {:?}: {}", path, e))?
                .to_path_buf();

            let meta = entry
                .metadata()
                .map_err(|e| format!("Failed to query metadata for {:?}: {}", path, e))?;
            let size = meta.len();

            let file =
                File::open(&path).map_err(|e| format!("Failed to open file {:?}: {}", path, e))?;
            let mut reader = BufReader::with_capacity(64 * 1024, file);
            let mut hasher = blake3::Hasher::new();
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = reader
                    .read(&mut buf)
                    .map_err(|e| format!("Failed to read {:?}: {}", path, e))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            let hash = *hasher.finalize().as_bytes();

            out.insert(rel_path, (size, hash));
        }
    }

    Ok(())
}

/// Recursively compares two directories, verifying that every non-ignored file in `src`
/// exists in `dst` with identical byte size and identical `blake3` hash.
pub fn verify_directories_match(src: &Path, dst: &Path) -> Result<CorpusVerifyStats, String> {
    if !src.exists() {
        return Err(format!("Source directory does not exist: {:?}", src));
    }
    if !dst.exists() {
        return Err(format!("Destination directory does not exist: {:?}", dst));
    }

    let mut src_files = BTreeMap::new();
    let mut dst_files = BTreeMap::new();
    let mut src_dirs = 0;
    let mut dst_dirs = 0;

    collect_tree_hashes(src, src, &mut src_files, &mut src_dirs)?;
    collect_tree_hashes(dst, dst, &mut dst_files, &mut dst_dirs)?;

    let mut total_bytes = 0u64;

    for (rel_path, (src_size, src_hash)) in &src_files {
        match dst_files.get(rel_path) {
            None => {
                return Err(format!(
                    "File present in src but missing in dst: {:?}",
                    rel_path
                ));
            }
            Some((dst_size, dst_hash)) => {
                if src_size != dst_size {
                    return Err(format!(
                        "Size mismatch for {:?}: src={} bytes, dst={} bytes",
                        rel_path, src_size, dst_size
                    ));
                }
                if src_hash != dst_hash {
                    return Err(format!(
                        "BLAKE3 hash mismatch for {:?}: src={}, dst={}",
                        rel_path,
                        data_encoding::HEXLOWER.encode(src_hash),
                        data_encoding::HEXLOWER.encode(dst_hash)
                    ));
                }
                total_bytes += src_size;
            }
        }
    }

    for rel_path in dst_files.keys() {
        if !src_files.contains_key(rel_path) {
            return Err(format!(
                "Extra unexpected file in destination: {:?}",
                rel_path
            ));
        }
    }

    Ok(CorpusVerifyStats {
        file_count: src_files.len(),
        dir_count: src_dirs.max(dst_dirs),
        total_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_generate_small_tree_and_verify() {
        let temp_src = tempdir().unwrap();
        let temp_dst = tempdir().unwrap();

        let files = generate_small_file_tree(temp_src.path(), 20, 3, 4096).unwrap();
        assert_eq!(files.len(), 20);

        // Copy all files from src to dst
        for f in &files {
            let rel = f.strip_prefix(temp_src.path()).unwrap();
            let dest_f = temp_dst.path().join(rel);
            std::fs::create_dir_all(dest_f.parent().unwrap()).unwrap();
            std::fs::copy(f, dest_f).unwrap();
        }

        let stats = verify_directories_match(temp_src.path(), temp_dst.path()).unwrap();
        assert_eq!(stats.file_count, 20);
        assert!(stats.total_bytes > 0);
    }

    #[test]
    fn test_generate_large_file() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("large.bin");
        generate_large_file(&path, 5 * 1024 * 1024, 42).unwrap();

        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!(meta.len(), 5 * 1024 * 1024);
    }
}
