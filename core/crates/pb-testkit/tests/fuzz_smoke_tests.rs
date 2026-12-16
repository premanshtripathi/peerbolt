// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic Fuzz Smoke Tests (§3.2, §11.1).
//!
//! Feeds 2,500+ pseudo-random, boundary, and mutated byte inputs through all 5 parser
//! fuzz targets during `cargo test --workspace` to ensure zero panics, unbounded memory,
//! or crashes on hostile/malformed wire and storage inputs.

use std::io::Write;
use tempfile::NamedTempFile;

use pb_proto::beacon::Beacon;
use pb_proto::decode_cbor;
use pb_proto::frame::FrameHeader;
use pb_proto::hello::Hello;
use pb_proto::messages::{
    ControlMessage, ManifestAckPayload, ManifestPagePayload, Offer, OfferReply,
};
use pb_proto::path::validate_wire_path;
use pb_storage::journal::Journal;
use pb_storage::sanitize::{SafeRelativePath, TargetOsProfile};

/// Deterministic 64-bit linear congruential generator for reproducible fuzz inputs.
struct FuzzRng {
    state: u64,
}

impl FuzzRng {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state
    }

    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    fn next_u8(&mut self) -> u8 {
        (self.next_u64() >> 56) as u8
    }

    fn fill_bytes(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let val = self.next_u64().to_le_bytes();
            let len = chunk.len();
            chunk.copy_from_slice(&val[..len]);
        }
    }
}

#[test]
fn test_fuzz_smoke_suite_2500_iterations() {
    let mut rng = FuzzRng::new(0xC001_CAFE_DEAD_BEEF);

    // Initial corpus of fixed boundary vectors
    let boundary_vectors: Vec<Vec<u8>> = vec![
        vec![],
        vec![0x00],
        vec![0xFF],
        vec![0x7F],
        vec![0x80],
        vec![0x55; 16],
        vec![0xAA; 20],
        vec![0x00; 20],
        vec![0xFF; 20],
        vec![0x00; 57],
        vec![0xFF; 57],
        vec![0x00; 64],
        vec![0xFF; 64],
        b"PBB1".to_vec(),
        vec![0x00; 128],
        vec![0xFF; 128],
        // Valid CBOR prefixes
        vec![0xA0],             // empty map
        vec![0x80],             // empty array
        vec![0xBF, 0xFF],       // indefinite length map
        vec![0x1B, 0xFF, 0xFF], // huge int
    ];

    let mut total_tested = 0usize;

    // Process fixed boundary vectors first
    for vec in &boundary_vectors {
        exercise_all_targets(vec, total_tested.is_multiple_of(20));
        total_tested += 1;
    }

    // 2,500 deterministic pseudo-random & mutated inputs
    while total_tested < 2500 {
        let mode = rng.next_u32() % 6;
        let input = match mode {
            0 => {
                // Short random byte slice (0..64 bytes)
                let len = (rng.next_u32() % 65) as usize;
                let mut b = vec![0u8; len];
                rng.fill_bytes(&mut b);
                b
            }
            1 => {
                // Exact packet length slice (20, 57, 64, or 128 bytes)
                let len = match rng.next_u32() % 4 {
                    0 => 20,
                    1 => 57,
                    2 => 64,
                    _ => 128,
                };
                let mut b = vec![0u8; len];
                rng.fill_bytes(&mut b);
                b
            }
            2 => {
                // Mutated magic header (first 4 bytes valid, remainder random)
                let magics = [b"PB01", b"PBB1", b"\xA1\x62id"];
                let magic = magics[(rng.next_u32() as usize) % magics.len()];
                let len = 4 + (rng.next_u32() % 256) as usize;
                let mut b = vec![0u8; len];
                rng.fill_bytes(&mut b);
                b[..magic.len()].copy_from_slice(magic);
                b
            }
            3 => {
                // Highly repetitive or sparse buffers
                let len = (rng.next_u32() % 512) as usize;
                let byte_val = rng.next_u8();
                vec![byte_val; len]
            }
            4 => {
                // Hostile path strings
                let candidates = [
                    "../../etc/passwd",
                    "/root/sensitive",
                    "C:\\Windows\\System32",
                    "COM1.txt",
                    "NUL",
                    "AUX",
                    "valid/dir/../../escape",
                    "path/\u{202E}txt.exe", // RLO bidi override
                    "trailing/dot./",
                    "spaces/   ",
                    "nested/1/2/3/4/5/6/7/8/9/10/file.dat",
                    "emoji/\u{1F600}/\u{1F4A9}/test.png",
                    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                ];
                let chosen = candidates[(rng.next_u32() as usize) % candidates.len()];
                let mut bytes = chosen.as_bytes().to_vec();
                if rng.next_u32().is_multiple_of(2) && !bytes.is_empty() {
                    let idx = (rng.next_u32() as usize) % bytes.len();
                    bytes[idx] = rng.next_u8();
                }
                bytes
            }
            _ => {
                // Medium random buffer (64..2048 bytes)
                let len = 64 + (rng.next_u32() % 1984) as usize;
                let mut b = vec![0u8; len];
                rng.fill_bytes(&mut b);
                b
            }
        };

        // Every 25 iterations, exercise journal replay with disk write
        let run_journal = total_tested.is_multiple_of(25);
        exercise_all_targets(&input, run_journal);
        total_tested += 1;
    }

    assert!(
        total_tested >= 2500,
        "Completed {total_tested} fuzz smoke iterations without panics"
    );
}

/// Executes all 5 parser targets against the provided byte slice, asserting no panic occurs.
fn exercise_all_targets(data: &[u8], test_journal: bool) {
    // Target 1: Hello & Beacon
    let _ = Hello::decode_slice(data);
    let _ = Beacon::decode_slice(data);

    // Target 2: FrameHeader
    let _ = FrameHeader::decode_slice(data);

    // Target 3: Control CBOR
    let _: Result<Offer, _> = decode_cbor(data);
    let _: Result<OfferReply, _> = decode_cbor(data);
    let _: Result<ManifestPagePayload, _> = decode_cbor(data);
    let _: Result<ManifestAckPayload, _> = decode_cbor(data);
    let _: Result<ControlMessage, _> = decode_cbor(data);

    // Target 4: Path Sanitizer
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = validate_wire_path(s);
        let _ = SafeRelativePath::from_wire_path(s, TargetOsProfile::WindowsOrFat);
        let _ = SafeRelativePath::from_wire_path(s, TargetOsProfile::MacOs);
        let _ = SafeRelativePath::from_wire_path(s, TargetOsProfile::Unix);
    }

    // Target 5: Zstd Bounded Decompressor (E1)
    let _ = pb_transfer::compress::decompress_bounded(data, 64 * 1024);

    // Target 6: Noise Control Listener Handshake msg1 parser (E1)
    if let Ok(id) = pb_crypto::identity::IdentityKeyPair::from_secret_bytes([0x42u8; 32]) {
        if let Ok(mut listener) = pb_crypto::noise::ControlListenerHandshake::new(
            id.secret_key(),
            pb_proto::hello::CipherSuite::ChaCha20Poly1305,
            b"fuzz-prologue",
            [0x11u8; 32],
        ) {
            let _ = listener.read_msg1(data);
        }
    }

    // Target 7: Journal Replay
    if test_journal {
        if let Ok(mut tmp) = NamedTempFile::new() {
            if tmp.write_all(data).is_ok() && tmp.flush().is_ok() {
                let _ = Journal::replay(tmp.path());
            }
        }
    }
}
