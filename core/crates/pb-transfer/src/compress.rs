// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Adaptive `zstd` compression and decompression bomb defense.
//!
//! Defined in `docs/PLAN_V2.md` (§2.4 TM-08, §6.13).

use std::io::Read;

use pb_proto::WireErrorCode;

use crate::error::TransferError;

/// Known pre-compressed file extensions to skip during adaptive compression (§6.13, #41e / A5).
pub const KNOWN_COMPRESSED_EXTENSIONS: &[&str] = &[
    // Images & camera RAW
    "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "jxl", "cr2", "nef", "arw", "dng",
    // Video & audio
    "mp4", "m4v", "mkv", "mov", "webm", "ogv", "vob", "mp3", "m4a", "aac", "flac", "ogg", "oga",
    "opus", // Archives & compression containers
    "zip", "7z", "rar", "gz", "tgz", "bz2", "xz", "zst", "zstd", "br", "lz4", "lzma", "cbz", "cbr",
    // Packages, disk images, fonts & compressed office/ebook containers
    "apk", "aab", "ipa", "dmg", "deb", "rpm", "appimage", "jar", "war", "aar", "whl", "woff2",
    "docx", "xlsx", "pptx", "odt", "ods", "odp", "epub",
];

/// Minimum payload length in bytes required to consider compression.
pub const MIN_COMPRESS_BYTES: usize = 4096;

/// Threshold goodput in bytes per second (300 MB/s = 300,000,000 B/s) above which compression is bypassed (§6.13).
pub const SPEED_BYPASS_COMPRESSION_BPS: u64 = 300_000_000;

/// Maximum Zstandard decoder window log (`2^22 = 4 MiB`), matching `MAX_FRAME_PAYLOAD`
/// and preventing hostile frames from forcing 64–128 MiB decoder window allocations.
pub const MAX_ZSTD_WINDOW_LOG: u32 = 22;

/// Checks if a file extension matches the known pre-compressed skip list.
#[must_use]
pub fn is_known_compressed_extension(ext: &str) -> bool {
    let lower = ext.trim_start_matches('.').to_ascii_lowercase();
    KNOWN_COMPRESSED_EXTENSIONS.contains(&lower.as_str())
}

/// Checks if a file path has an extension matching the known pre-compressed skip list.
#[must_use]
pub fn is_known_compressed_path(path: &str) -> bool {
    if let Some(pos) = path.rfind('.') {
        is_known_compressed_extension(&path[pos + 1..])
    } else {
        false
    }
}

/// Reusable per-worker Zstandard bulk compressor that keeps its `CCtx` across chunks (#41e / A5).
pub struct ReusableZstdCompressor {
    compressor: zstd::bulk::Compressor<'static>,
    level: i32,
}

impl ReusableZstdCompressor {
    /// Creates a reusable bulk compressor initialized at `level` (clamped to `1..=3`).
    pub fn new(level: i32) -> std::io::Result<Self> {
        let clamped = level.clamp(1, 3);
        let compressor = zstd::bulk::Compressor::new(clamped)?;
        Ok(Self {
            compressor,
            level: clamped,
        })
    }

    /// Compresses `data` if link speed, extension, size, and 64 KiB sample ratio (< 85%) warrant it.
    pub fn maybe_compress_unit(
        &mut self,
        data: &[u8],
        is_known_compressed_ext: bool,
        link_speed_bps: u64,
        level: i32,
    ) -> (Vec<u8>, bool) {
        if link_speed_bps >= SPEED_BYPASS_COMPRESSION_BPS
            || is_known_compressed_ext
            || data.len() < MIN_COMPRESS_BYTES
        {
            return (data.to_vec(), false);
        }

        let clamped = level.clamp(1, 3);
        if clamped != self.level && self.compressor.set_compression_level(clamped).is_ok() {
            self.level = clamped;
        }

        let sample_len = std::cmp::min(data.len(), 65_536);
        let sample = &data[..sample_len];
        let sample_compressed = match self.compressor.compress(sample) {
            Ok(c) => c,
            Err(_) => return (data.to_vec(), false),
        };

        if sample_compressed.len() * 100 >= sample_len * 85 {
            return (data.to_vec(), false);
        }

        // Fast path: if the whole unit fit in the 64 KiB sample, reuse sample_compressed directly.
        if sample_len == data.len() {
            return (sample_compressed, true);
        }

        match self.compressor.compress(data) {
            Ok(full_compressed) if full_compressed.len() < data.len() => (full_compressed, true),
            _ => (data.to_vec(), false),
        }
    }
}

/// Selectively compresses `data` using Zstandard (levels 1..=3) if conditions are met.
///
/// Compression is only attempted if:
/// - Goodput link speed is below 300 MB/s (`link_speed_bps < 300_000_000`).
/// - The file extension is not in `KNOWN_COMPRESSED_EXTENSIONS`.
/// - `data.len() >= 4096` bytes.
/// - A 64 KiB sample compresses to `< 85%` of its original size.
///
/// Returns `(payload, is_compressed)`.
pub fn maybe_compress_unit(
    data: &[u8],
    is_known_compressed_ext: bool,
    link_speed_bps: u64,
    level: i32,
) -> (Vec<u8>, bool) {
    if link_speed_bps >= SPEED_BYPASS_COMPRESSION_BPS
        || is_known_compressed_ext
        || data.len() < MIN_COMPRESS_BYTES
    {
        return (data.to_vec(), false);
    }

    let sample_len = std::cmp::min(data.len(), 65_536);
    let sample = &data[..sample_len];
    let level = level.clamp(1, 3);

    // Test sample first
    let sample_compressed = match zstd::encode_all(sample, level) {
        Ok(c) => c,
        Err(_) => return (data.to_vec(), false),
    };

    // Require sample compressed size to be strictly < 85% of original sample
    if sample_compressed.len() * 100 >= sample_len * 85 {
        return (data.to_vec(), false);
    }

    // Compress full unit
    match zstd::encode_all(data, level) {
        Ok(full_compressed) if full_compressed.len() < data.len() => (full_compressed, true),
        _ => (data.to_vec(), false),
    }
}

/// Decompresses `compressed` using streaming Zstandard decompression under strict length
/// and decoder-window bounds.
///
/// **Decompression Bomb Defense (§2.4 TM-08 & §6.13):**
/// - Caps the Zstd decoder window to `MAX_ZSTD_WINDOW_LOG` (`2^22 = 4 MiB`) so hostile frames
///   cannot allocate large decoder history buffers.
/// - Bounds total decompressed output strictly to `max_expected_len` (without a brittle
///   compression-ratio cap that would falsely reject zero-heavy `.iso`/`.bin` files).
/// - Aborts immediately during streaming if output exceeds `max_expected_len` by even 1 byte,
///   returning `TransferError::DecompressionBomb` (`WireErrorCode::Limit`).
///
/// # Errors
/// Returns `TransferError::DecompressionBomb` or `TransferError::Wire(WireErrorCode::Limit)`
/// if the output length or window cap is exceeded, or `TransferError::Protocol` on empty,
/// truncated, or malformed compressed streams.
pub fn decompress_bounded(
    compressed: &[u8],
    max_expected_len: usize,
) -> Result<Vec<u8>, TransferError> {
    if compressed.is_empty() {
        return Err(TransferError::Protocol("Empty zstd stream".to_string()));
    }

    let mut decoder = zstd::stream::read::Decoder::new(compressed)
        .map_err(|e| TransferError::Protocol(format!("Invalid zstd stream: {e}")))?;
    decoder
        .window_log_max(MAX_ZSTD_WINDOW_LOG)
        .map_err(|e| TransferError::Protocol(format!("Failed to set zstd window_log_max: {e}")))?;

    let mut out = Vec::with_capacity(std::cmp::min(max_expected_len, 65_536));
    let mut chunk = [0u8; 16_384];

    loop {
        let n = decoder.read(&mut chunk).map_err(|e| {
            let msg = e.to_string();
            let lower = msg.to_ascii_lowercase();
            if lower.contains("too much memory") || lower.contains("window") {
                TransferError::Wire(WireErrorCode::Limit)
            } else {
                TransferError::Protocol(format!("Decompression read error: {msg}"))
            }
        })?;
        if n == 0 {
            break;
        }

        if out.len().saturating_add(n) > max_expected_len {
            return Err(TransferError::DecompressionBomb {
                expected: max_expected_len,
                max_allowed: max_expected_len,
            });
        }

        out.extend_from_slice(&chunk[..n]);
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_known_compressed_extensions() {
        assert!(is_known_compressed_extension("zip"));
        assert!(is_known_compressed_extension(".PNG"));
        assert!(is_known_compressed_extension("mp4"));
        assert!(!is_known_compressed_extension("txt"));
        assert!(!is_known_compressed_extension("bin"));

        assert!(is_known_compressed_path("folder/image.webp"));
        assert!(!is_known_compressed_path("folder/document.pdf"));
    }

    #[test]
    fn test_maybe_compress_unit_compressible() {
        let pattern = b"Peerbolt high-performance encrypted peer-to-peer file transfer engine.\n";
        let data = pattern.repeat(1000); // ~74 KiB
        let (compressed, is_comp) = maybe_compress_unit(&data, false, 10_000_000, 3);
        assert!(is_comp);
        assert!(compressed.len() < data.len());

        let decompressed = decompress_bounded(&compressed, data.len()).unwrap();
        assert_eq!(decompressed, data);
    }

    #[test]
    fn test_maybe_compress_unit_incompressible() {
        // High link speed bypass
        let data = vec![b'A'; 10_000];
        let (_, is_comp) = maybe_compress_unit(&data, false, 350_000_000, 3);
        assert!(!is_comp);

        // Pre-compressed extension bypass
        let (_, is_comp) = maybe_compress_unit(&data, true, 10_000_000, 3);
        assert!(!is_comp);

        // Small data bypass
        let small = vec![b'A'; 1000];
        let (_, is_comp) = maybe_compress_unit(&small, false, 10_000_000, 3);
        assert!(!is_comp);
    }

    #[test]
    fn test_zero_filled_chunk_round_trip() {
        // 2 MiB of zeroes compresses >20,000:1; must succeed when expected length allows it.
        let zeros = vec![0u8; 2 * 1024 * 1024];
        let (compressed, is_comp) = maybe_compress_unit(&zeros, false, 10_000_000, 3);
        assert!(is_comp);
        assert!(compressed.len() < 1024);

        let decompressed = decompress_bounded(&compressed, zeros.len()).unwrap();
        assert_eq!(decompressed.len(), zeros.len());
        assert_eq!(decompressed, zeros);
    }

    #[test]
    fn test_decompression_bomb_rejected_at_expected_plus_one() {
        let payload = vec![0u8; 256 * 1024 + 1];
        let compressed = zstd::encode_all(&payload[..], 3).unwrap();

        // Exact expected size passes
        let exact = decompress_bounded(&compressed, payload.len()).unwrap();
        assert_eq!(exact.len(), payload.len());

        // Expected + 1 byte must abort with WireErrorCode::Limit
        let res = decompress_bounded(&compressed, payload.len() - 1);
        assert!(matches!(res, Err(TransferError::DecompressionBomb { .. })));
        if let Err(e) = res {
            assert_eq!(e.to_wire_code(), WireErrorCode::Limit);
        }
    }

    #[test]
    fn test_truncated_and_empty_zstd_frames_rejected() {
        // Empty payload
        let empty_res = decompress_bounded(&[], 1024);
        assert!(matches!(empty_res, Err(TransferError::Protocol(_))));

        // Truncated valid frame (cut mid-stream)
        let data = b"Peerbolt truncated zstd frame test payload ".repeat(512);
        let compressed = zstd::encode_all(&data[..], 3).unwrap();
        assert!(compressed.len() > 8);
        let truncated = &compressed[..compressed.len() / 2];

        let trunc_res = decompress_bounded(truncated, data.len());
        assert!(matches!(trunc_res, Err(TransferError::Protocol(_))));
    }

    #[test]
    fn test_oversized_zstd_window_rejected() {
        // Encode a streaming frame (unknown content size) requesting a 2^24 (16 MiB) window,
        // which exceeds MAX_ZSTD_WINDOW_LOG (22 = 4 MiB).
        let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 1).unwrap();
        encoder.window_log(MAX_ZSTD_WINDOW_LOG + 2).unwrap();
        encoder.write_all(&vec![b'Z'; 128 * 1024]).unwrap();
        let compressed = encoder.finish().unwrap();

        let res = decompress_bounded(&compressed, 256 * 1024);
        assert!(
            matches!(res, Err(TransferError::Wire(WireErrorCode::Limit))),
            "expected WireErrorCode::Limit for oversized window, got {res:?}"
        );
        if let Err(e) = res {
            assert_eq!(e.to_wire_code(), WireErrorCode::Limit);
        }
    }

    #[test]
    fn test_expanded_precompressed_extensions_and_reusable_compressor() {
        for path in [
            "photo.HEIC",
            "frame.avif",
            "deck.pptx",
            "sheet.xlsx",
            "report.docx",
            "book.epub",
            "bundle.jar",
            "archive.lz4",
            "asset.br",
            "audio.opus",
            "pkg.deb",
        ] {
            assert!(
                is_known_compressed_path(path),
                "expected {path} to be in KNOWN_COMPRESSED_EXTENSIONS"
            );
        }
        assert!(!is_known_compressed_path("logs/server.log"));
        assert!(!is_known_compressed_path("src/main.rs"));

        let mut reusable = ReusableZstdCompressor::new(2).unwrap();
        let compressible = vec![b'A'; 128 * 1024];
        let (c1, ok1) = reusable.maybe_compress_unit(&compressible, false, 10_000_000, 2);
        assert!(ok1);
        assert!(c1.len() < compressible.len() / 10);
        let rt1 = decompress_bounded(&c1, compressible.len()).unwrap();
        assert_eq!(rt1, compressible);

        // Reuse across a small <= 64 KiB unit (single-pass sample reuse path)
        let small = vec![b'Z'; 32 * 1024];
        let (c2, ok2) = reusable.maybe_compress_unit(&small, false, 10_000_000, 3);
        assert!(ok2);
        let rt2 = decompress_bounded(&c2, small.len()).unwrap();
        assert_eq!(rt2, small);

        // Incompressible data skipped cleanly
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let random: Vec<u8> = (0..128 * 1024)
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                (x >> 56) as u8
            })
            .collect();
        let (c3, ok3) = reusable.maybe_compress_unit(&random, false, 10_000_000, 2);
        assert!(!ok3);
        assert_eq!(c3, random);
    }
}
