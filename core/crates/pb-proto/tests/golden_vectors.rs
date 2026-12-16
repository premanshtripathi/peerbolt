// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Golden byte vector tests for pb-proto.
//!
//! Covers:
//! - FrameHeader (including worked hex example Appendix D.3)
//! - Hello pre-handshake 64-byte vector
//! - Beacon 128-byte UDP vector

use pb_proto::beacon::{Beacon, BeaconFlags};
use pb_proto::frame::{FrameFlags, FrameHeader, FrameType};
use pb_proto::hello::{
    Hello, HelloIntent, TransportRole, CIPHER_AES_GCM_HW, CIPHER_CHACHA20_POLY1305,
    FEATURE_AWARE_BRIDGE, FEATURE_MULTIPATH, FEATURE_ZSTD,
};

#[test]
fn test_golden_frame_header_appendix_d3() {
    // Worked example from Appendix D.3:
    // 10 00 00 00 | 00 00 00 2A | 00 00 00 00 00 80 00 00 | 00 40 00 00
    // type=FILE_CHUNK (0x10) flags=0 rsvd=0 unit_id=42 offset=8 MiB (8388608) len=4 MiB (4194304)
    let golden_bytes = [
        0x10, 0x00, 0x00, 0x00, // 0..4: ty=0x10, flags=0, rsvd=0, 0
        0x00, 0x00, 0x00, 0x2A, // 4..8: unit_id=42
        0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, // 8..16: offset=8,388,608
        0x00, 0x40, 0x00, 0x00, // 16..20: length=4,194,304
    ];

    let header = FrameHeader {
        ty: FrameType::FileChunk,
        flags: FrameFlags::empty(),
        unit_id: 42,
        offset: 8 * 1024 * 1024,
        len: 4 * 1024 * 1024,
    };

    // Verify encode matches exact golden hex
    assert_eq!(header.encode(), golden_bytes);

    // Verify decode parses golden hex exactly
    let decoded = FrameHeader::decode(&golden_bytes).expect("decode failed");
    assert_eq!(decoded.ty, FrameType::FileChunk);
    assert_eq!(decoded.flags.bits(), 0);
    assert_eq!(decoded.unit_id, 42);
    assert_eq!(decoded.offset, 8_388_608);
    assert_eq!(decoded.len, 4_194_304);
}

#[test]
fn test_golden_frame_header_with_flags_and_extension() {
    let golden_bytes = [
        0xE5, // type: Extension 0xE5
        0x07, // flags: ZSTD | LAST | NEEDS_ACK (1 | 2 | 4)
        0x00, 0x00, // reserved: 0, 0
        0x12, 0x34, 0x56, 0x78, // unit_id: 0x12345678
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, // offset
        0x00, 0x00, 0x10, 0x00, // len: 4096
    ];

    let decoded = FrameHeader::decode(&golden_bytes).expect("decode extension failed");
    assert_eq!(decoded.ty, FrameType::Extension(0xE5));
    assert!(decoded.flags.is_zstd());
    assert!(decoded.flags.is_last());
    assert!(decoded.flags.needs_ack());
    assert_eq!(decoded.unit_id, 0x12345678);
    assert_eq!(decoded.offset, 0x0102030405060708);
    assert_eq!(decoded.len, 4096);

    assert_eq!(decoded.encode(), golden_bytes);
}

#[test]
fn test_golden_hello_dialer() {
    let mut golden_bytes = [0u8; 64];
    // 0..4 Magic
    golden_bytes[0..4].copy_from_slice(b"PBH1");
    // 4..6 proto_min: 1
    golden_bytes[4..6].copy_from_slice(&1u16.to_be_bytes());
    // 6..8 proto_max: 2
    golden_bytes[6..8].copy_from_slice(&2u16.to_be_bytes());
    // 8 role: 0 (Dialer)
    golden_bytes[8] = 0;
    // 9 cipher_caps: bit 0 + bit 1 = 3
    golden_bytes[9] = CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305;
    // 10..12 feature_bits: ZSTD | MULTIPATH | AWARE_BRIDGE = 7
    golden_bytes[10..12]
        .copy_from_slice(&(FEATURE_ZSTD | FEATURE_MULTIPATH | FEATURE_AWARE_BRIDGE).to_be_bytes());
    // 12 intent: 1 (QrPair)
    golden_bytes[12] = 1;
    // 13..16 reserved: 0, 0, 0
    golden_bytes[13..16].copy_from_slice(&[0, 0, 0]);
    // 16..48 sas_commit: 32 bytes of 0xAB
    golden_bytes[16..48].fill(0xAB);
    // 48..64 hint: 16 bytes of 0xCD
    golden_bytes[48..64].fill(0xCD);

    let hello = Hello {
        proto_min: 1,
        proto_max: 2,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_AES_GCM_HW | CIPHER_CHACHA20_POLY1305,
        feature_bits: FEATURE_ZSTD | FEATURE_MULTIPATH | FEATURE_AWARE_BRIDGE,
        intent: HelloIntent::QrPair,
        sas_commit: [0xAB; 32],
        hint: [0xCD; 16],
    };

    assert_eq!(hello.encode(), golden_bytes);

    let decoded = Hello::decode(&golden_bytes).expect("decode Hello golden failed");
    assert_eq!(decoded, hello);
}

#[test]
fn test_golden_hello_listener() {
    let mut golden_bytes = [0u8; 64];
    golden_bytes[0..4].copy_from_slice(b"PBH1");
    golden_bytes[4..6].copy_from_slice(&1u16.to_be_bytes());
    golden_bytes[6..8].copy_from_slice(&1u16.to_be_bytes());
    golden_bytes[8] = 1; // Listener
    golden_bytes[9] = CIPHER_CHACHA20_POLY1305;
    golden_bytes[10..12].copy_from_slice(&FEATURE_ZSTD.to_be_bytes());
    golden_bytes[12] = 0; // Normal
    golden_bytes[13..16].copy_from_slice(&[0, 0, 0]);
    // 16..48 sas_commit: MUST BE ALL ZERO for listener
    golden_bytes[16..48].fill(0);
    // 48..64 hint: all zero
    golden_bytes[48..64].fill(0);

    let hello = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Listener,
        cipher_caps: CIPHER_CHACHA20_POLY1305,
        feature_bits: FEATURE_ZSTD,
        intent: HelloIntent::Normal,
        sas_commit: [0u8; 32],
        hint: [0u8; 16],
    };

    assert_eq!(hello.encode(), golden_bytes);

    let decoded = Hello::decode(&golden_bytes).expect("decode listener hello failed");
    assert_eq!(decoded, hello);
}

#[test]
fn test_golden_beacon() {
    let mut golden_bytes = [0u8; 128];
    // 0..4 Magic
    golden_bytes[0..4].copy_from_slice(b"PBB1");
    // 4 Version: 1
    golden_bytes[4] = 1;
    // 5 Flags: LISTENING (1) | BUSY (2) = 3
    golden_bytes[5] = 3;
    // 6..8 Port: 41330 (0xA172)
    golden_bytes[6..8].copy_from_slice(&41330u16.to_be_bytes());
    // 8..24 Token: 16 bytes
    let token = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    golden_bytes[8..24].copy_from_slice(&token);
    // 24..32 Epoch: 1000
    golden_bytes[24..32].copy_from_slice(&1000u64.to_be_bytes());
    // 32 Name len: 12
    let name = "SecureDevice";
    golden_bytes[32] = name.len() as u8;
    // 33..45 Name
    golden_bytes[33..33 + name.len()].copy_from_slice(name.as_bytes());
    // 45..128 padding is 0

    let beacon = Beacon {
        version: 1,
        flags: BeaconFlags::from_bits(BeaconFlags::LISTENING | BeaconFlags::BUSY).unwrap(),
        tcp_port: 41330,
        token,
        epoch: 1000,
        display_name: name.to_string(),
    };

    assert_eq!(beacon.encode().unwrap(), golden_bytes);

    let decoded = Beacon::decode(&golden_bytes).expect("decode beacon failed");
    assert_eq!(decoded, beacon);
}
