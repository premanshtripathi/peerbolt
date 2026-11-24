//! Adaptive `zstd` compression and decompression bomb defense.
//!
//! Defined in `docs/PLAN_V2.md` (§2.4 TM-08, §6.13).

use std::io::Read;

use crate::error::TransferError;

/// Known pre-compressed file extensions to skip during adaptive compression (§6.13).
pub const KNOWN_COMPRESSED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "mp4", "mkv", "mov", "webm", "mp3", "aac", "flac", "ogg",
    "zip", "7z", "rar", "gz", "tgz", "bz2", "xz", "zst", "apk", "ipa", "dmg", "woff2",
];

/// Minimum payload length in bytes required to consider compression.
pub const MIN_COMPRESS_BYTES: usize = 4096;

/// Threshold goodput in bytes per second (300 MB/s = 300,000,000 bps) above which compression is bypassed.
pub const SPEED_BYPASS_COMPRESSION_BPS: u64 = 300_000_000;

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

/// Decompresses `compressed` using streaming Zstandard decompression under strict cap constraints.
///
/// **Decompression Bomb Defense (§2.4 TM-08 & §6.13):**
/// Streaming decompression is capped strictly at `min(max_expected_len, compressed.len().saturating_mul(1000))`.
/// If the output exceeds the cap at any point during decompression, aborts immediately
/// with `WireErrorCode::Limit`.
///
/// # Errors
/// Returns `TransferError::DecompressionBomb` (mapping to `WireErrorCode::Limit`) if cap is exceeded,
/// or `TransferError::Protocol` on malformed compressed stream.
pub fn decompress_bounded(
    compressed: &[u8],
    max_expected_len: usize,
) -> Result<Vec<u8>, TransferError> {
    let cap = std::cmp::min(max_expected_len, compressed.len().saturating_mul(1000));

    let mut decoder = zstd::stream::read::Decoder::new(compressed)
        .map_err(|e| TransferError::Protocol(format!("Invalid zstd stream: {e}")))?;

    let mut out = Vec::with_capacity(std::cmp::min(cap, 65_536));
    let mut chunk = [0u8; 16_384];

    loop {
        let n = decoder
            .read(&mut chunk)
            .map_err(|e| TransferError::Protocol(format!("Decompression read error: {e}")))?;
        if n == 0 {
            break;
        }

        if out.len().saturating_add(n) > cap {
            return Err(TransferError::DecompressionBomb {
                expected: max_expected_len,
                max_allowed: cap,
            });
        }

        out.extend_from_slice(&chunk[..n]);
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ss_proto::WireErrorCode;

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
        let pattern =
            b"SecureShare high-performance encrypted peer-to-peer file transfer engine.\n";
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
    fn test_decompression_bomb_rejected() {
        // Highly compressible payload: 2 MiB of zeroes compresses to very few bytes (~100 bytes)
        let large_payload = vec![0u8; 2 * 1024 * 1024];
        let compressed = zstd::encode_all(&large_payload[..], 3).unwrap();

        // 1. If max_expected_len is set to 50 KiB, it must reject exceeding expected size
        let res = decompress_bounded(&compressed, 50 * 1024);
        assert!(matches!(res, Err(TransferError::DecompressionBomb { .. })));
        if let Err(e) = res {
            assert_eq!(e.to_wire_code(), WireErrorCode::Limit);
        }

        // 2. If max_expected_len is set huge, 1,000:1 ratio cap applies
        // e.g. compressed.len() = ~100 bytes, cap = ~100_000 bytes, but original is 2,000,000 bytes
        let res_ratio = decompress_bounded(&compressed, 100 * 1024 * 1024);
        assert!(matches!(
            res_ratio,
            Err(TransferError::DecompressionBomb { .. })
        ));
    }
}
