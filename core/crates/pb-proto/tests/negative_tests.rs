// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Negative tests for pb-proto.
//!
//! Validates rejection of:
//! - Reserved bits and fields
//! - Oversize lengths and limits
//! - Version and cipher negotiation mismatches
//! - Corpus C6 adversarial path patterns
//! - Tampered buffers and corrupt CBOR payloads

use pb_proto::beacon::{Beacon, BeaconFlags};
use pb_proto::error::ProtoError;
use pb_proto::frame::{FrameFlags, FrameHeader, FrameType, WireErrorCode};
use pb_proto::hello::{
    negotiate, Hello, HelloIntent, TransportRole, CIPHER_AES_GCM_HW, CIPHER_CHACHA20_POLY1305,
};
use pb_proto::limits::{MAX_CONTROL_PAYLOAD, MAX_FRAME_PAYLOAD};
use pb_proto::messages::{decode_cbor, encode_cbor, Offer, OfferFeatures, OfferSummary};
use pb_proto::path::{validate_wire_path, PathError};

#[test]
fn test_hello_negative_reserved_bytes() {
    let mut bytes = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_CHACHA20_POLY1305,
        feature_bits: 0,
        intent: HelloIntent::Normal,
        sas_commit: [0; 32],
        hint: [0; 16],
    }
    .encode();

    // Bytes 13..16 are reserved
    bytes[13] = 1;
    assert_eq!(Hello::decode(&bytes), Err(ProtoError::ReservedNonZero));
    bytes[13] = 0;

    bytes[14] = 0x80;
    assert_eq!(Hello::decode(&bytes), Err(ProtoError::ReservedNonZero));
    bytes[14] = 0;

    bytes[15] = 0xFF;
    assert_eq!(Hello::decode(&bytes), Err(ProtoError::ReservedNonZero));
}

#[test]
fn test_hello_negative_listener_sas_commit() {
    let mut bytes = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Listener,
        cipher_caps: CIPHER_CHACHA20_POLY1305,
        feature_bits: 0,
        intent: HelloIntent::Normal,
        sas_commit: [0; 32],
        hint: [0; 16],
    }
    .encode();

    // Listener MUST have all-zero sas_commit (§5.2)
    bytes[16] = 1;
    assert_eq!(
        Hello::decode(&bytes),
        Err(ProtoError::ListenerSasCommitNonZero)
    );
    bytes[16] = 0;
    bytes[47] = 1;
    assert_eq!(
        Hello::decode(&bytes),
        Err(ProtoError::ListenerSasCommitNonZero)
    );
}

#[test]
fn test_hello_negative_invalid_magic() {
    let mut bytes = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_CHACHA20_POLY1305,
        feature_bits: 0,
        intent: HelloIntent::Normal,
        sas_commit: [0; 32],
        hint: [0; 16],
    }
    .encode();

    bytes[0] = b'X';
    assert!(matches!(
        Hello::decode(&bytes),
        Err(ProtoError::InvalidMagic { .. })
    ));
}

#[test]
fn test_hello_negative_invalid_version_range() {
    let mut bytes = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_CHACHA20_POLY1305,
        feature_bits: 0,
        intent: HelloIntent::Normal,
        sas_commit: [0; 32],
        hint: [0; 16],
    }
    .encode();

    // min=2, max=1
    bytes[4..6].copy_from_slice(&2u16.to_be_bytes());
    bytes[6..8].copy_from_slice(&1u16.to_be_bytes());
    assert_eq!(
        Hello::decode(&bytes),
        Err(ProtoError::InvalidVersionRange { min: 2, max: 1 })
    );
}

#[test]
fn test_hello_negative_invalid_role_and_intent() {
    let mut bytes = Hello {
        proto_min: 1,
        proto_max: 1,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_CHACHA20_POLY1305,
        feature_bits: 0,
        intent: HelloIntent::Normal,
        sas_commit: [0; 32],
        hint: [0; 16],
    }
    .encode();

    bytes[8] = 2; // Invalid role
    assert_eq!(Hello::decode(&bytes), Err(ProtoError::InvalidRole(2)));
    bytes[8] = 0;

    bytes[12] = 4; // Invalid intent
    assert_eq!(Hello::decode(&bytes), Err(ProtoError::InvalidIntent(4)));
}

#[test]
fn test_hello_negative_buffer_length() {
    assert_eq!(
        Hello::decode_slice(&[0u8; 63]),
        Err(ProtoError::InvalidHelloLength(63))
    );
    assert_eq!(
        Hello::decode_slice(&[0u8; 65]),
        Err(ProtoError::InvalidHelloLength(65))
    );
}

#[test]
fn test_negotiate_negative_cases() {
    let base_dialer = Hello {
        proto_min: 1,
        proto_max: 2,
        role: TransportRole::Dialer,
        cipher_caps: CIPHER_AES_GCM_HW,
        feature_bits: 0,
        intent: HelloIntent::Normal,
        sas_commit: [0; 32],
        hint: [0; 16],
    };

    let base_listener = Hello {
        proto_min: 1,
        proto_max: 2,
        role: TransportRole::Listener,
        cipher_caps: CIPHER_CHACHA20_POLY1305,
        feature_bits: 0,
        intent: HelloIntent::Normal,
        sas_commit: [0; 32],
        hint: [0; 16],
    };

    // Role mismatch
    let mut wrong_dialer = base_dialer;
    wrong_dialer.role = TransportRole::Listener;
    assert!(matches!(
        negotiate(&wrong_dialer, &base_listener),
        Err(ProtoError::InvalidRoleNegotiation(_))
    ));

    let mut wrong_listener = base_listener;
    wrong_listener.role = TransportRole::Dialer;
    assert!(matches!(
        negotiate(&base_dialer, &wrong_listener),
        Err(ProtoError::InvalidRoleNegotiation(_))
    ));

    // No common version
    let mut v_listener = base_listener;
    v_listener.proto_min = 3;
    v_listener.proto_max = 4;
    v_listener.cipher_caps = CIPHER_AES_GCM_HW;
    assert!(matches!(
        negotiate(&base_dialer, &v_listener),
        Err(ProtoError::NoCommonVersion { .. })
    ));

    // No common cipher suite
    assert!(matches!(
        negotiate(&base_dialer, &base_listener),
        Err(ProtoError::NoCommonCipherSuite { .. })
    ));
}

#[test]
fn test_frame_header_negative_reserved_bytes() {
    let mut b = FrameHeader {
        ty: FrameType::Offer,
        flags: FrameFlags::empty(),
        unit_id: 0,
        offset: 0,
        len: 10,
    }
    .encode();

    b[2] = 1;
    assert_eq!(FrameHeader::decode(&b), Err(ProtoError::ReservedNonZero));
    b[2] = 0;
    b[3] = 0x80;
    assert_eq!(FrameHeader::decode(&b), Err(ProtoError::ReservedNonZero));
}

#[test]
fn test_frame_header_negative_reserved_flags() {
    let mut b = FrameHeader {
        ty: FrameType::Offer,
        flags: FrameFlags::empty(),
        unit_id: 0,
        offset: 0,
        len: 10,
    }
    .encode();

    for bit in 3..8 {
        b[1] = 1 << bit;
        assert_eq!(
            FrameHeader::decode(&b),
            Err(ProtoError::ReservedFlags(1 << bit))
        );
    }
}

#[test]
fn test_frame_header_negative_unknown_type() {
    let mut b = FrameHeader {
        ty: FrameType::Offer,
        flags: FrameFlags::empty(),
        unit_id: 0,
        offset: 0,
        len: 10,
    }
    .encode();

    b[0] = 0x06; // Reserved / unknown
    assert_eq!(
        FrameHeader::decode(&b),
        Err(ProtoError::UnknownFrameType(0x06))
    );
    b[0] = 0x00;
    assert_eq!(
        FrameHeader::decode(&b),
        Err(ProtoError::UnknownFrameType(0x00))
    );
    b[0] = 0xFF;
    assert_eq!(
        FrameHeader::decode(&b),
        Err(ProtoError::UnknownFrameType(0xFF))
    );
}

#[test]
fn test_frame_header_negative_oversize_payload() {
    let mut b = FrameHeader {
        ty: FrameType::FileChunk,
        flags: FrameFlags::empty(),
        unit_id: 1,
        offset: 0,
        len: 0,
    }
    .encode();

    let over = MAX_FRAME_PAYLOAD + 1;
    b[16..20].copy_from_slice(&over.to_be_bytes());
    assert_eq!(
        FrameHeader::decode(&b),
        Err(ProtoError::FramePayloadTooLarge {
            len: over,
            max: MAX_FRAME_PAYLOAD,
        })
    );
}

#[test]
fn test_frame_header_negative_buffer_len() {
    assert_eq!(
        FrameHeader::decode_slice(&[0u8; 19]),
        Err(ProtoError::InvalidHeaderLength(19))
    );
    assert_eq!(
        FrameHeader::decode_slice(&[0u8; 21]),
        Err(ProtoError::InvalidHeaderLength(21))
    );
}

#[test]
fn test_beacon_negative_magic_and_length() {
    assert_eq!(
        Beacon::decode_slice(&[0u8; 127]),
        Err(ProtoError::BeaconInvalidLength(127))
    );
    assert_eq!(
        Beacon::decode_slice(&[0u8; 129]),
        Err(ProtoError::BeaconInvalidLength(129))
    );

    let mut b = [0u8; 128];
    b[0..4].copy_from_slice(b"XXXX");
    assert!(matches!(
        Beacon::decode(&b),
        Err(ProtoError::InvalidMagic { .. })
    ));
}

#[test]
fn test_beacon_negative_reserved_flags() {
    let mut b = Beacon {
        version: 1,
        flags: BeaconFlags::empty(),
        tcp_port: 41330,
        token: [0; 16],
        epoch: 0,
        display_name: String::new(),
    }
    .encode()
    .unwrap();

    b[5] = 1 << 4; // bit 4 reserved
    assert_eq!(
        Beacon::decode(&b),
        Err(ProtoError::ReservedBeaconFlags(1 << 4))
    );
}

#[test]
fn test_beacon_negative_contacts_with_name() {
    let beacon = Beacon {
        version: 1,
        flags: BeaconFlags::from_bits(BeaconFlags::CONTACTS_ONLY).unwrap(),
        tcp_port: 41330,
        token: [0; 16],
        epoch: 0,
        display_name: "NameNotAllowedInContactsMode".to_string(),
    };
    assert_eq!(beacon.encode(), Err(ProtoError::BeaconContactsWithName));

    // Tamper on wire
    let mut b = Beacon {
        version: 1,
        flags: BeaconFlags::from_bits(BeaconFlags::CONTACTS_ONLY).unwrap(),
        tcp_port: 41330,
        token: [0; 16],
        epoch: 0,
        display_name: String::new(),
    }
    .encode()
    .unwrap();

    b[32] = 5;
    b[33..38].copy_from_slice(b"Alice");
    assert_eq!(Beacon::decode(&b), Err(ProtoError::BeaconContactsWithName));
}

#[test]
fn test_beacon_negative_name_too_long() {
    let long_name = "a".repeat(49);
    let beacon = Beacon {
        version: 1,
        flags: BeaconFlags::empty(),
        tcp_port: 41330,
        token: [0; 16],
        epoch: 0,
        display_name: long_name,
    };
    assert_eq!(beacon.encode(), Err(ProtoError::BeaconNameTooLong(49)));
}

#[test]
fn test_beacon_negative_nonzero_padding() {
    let mut b = Beacon {
        version: 1,
        flags: BeaconFlags::empty(),
        tcp_port: 41330,
        token: [0; 16],
        epoch: 0,
        display_name: "Alice".to_string(),
    }
    .encode()
    .unwrap();

    // 33 + 5 = 38 is first padding byte
    b[38] = 1;
    assert_eq!(
        Beacon::decode(&b),
        Err(ProtoError::BeaconNonZeroPadding(38))
    );

    b[38] = 0;
    b[127] = 0xFF;
    assert_eq!(
        Beacon::decode(&b),
        Err(ProtoError::BeaconNonZeroPadding(127))
    );
}

#[test]
fn test_cbor_negative_oversize() {
    let large_bytes = vec![0u8; MAX_CONTROL_PAYLOAD + 1];
    let res: Result<Offer, _> = decode_cbor(&large_bytes);
    assert_eq!(
        res,
        Err(ProtoError::PayloadTooLarge {
            len: MAX_CONTROL_PAYLOAD + 1,
            max: MAX_CONTROL_PAYLOAD,
        })
    );

    // Oversize encode
    let big_offer = Offer {
        offer_id: [0; 16],
        summary: OfferSummary {
            root_names: vec!["a".repeat(250); 4500], // pushes CBOR past 1 MiB
            files_est: 1,
            dirs_est: 1,
            bytes_est: 1,
            estimate_final: true,
            has_executables_hint: false,
        },
        features: OfferFeatures::default(),
    };
    let encode_res = encode_cbor(&big_offer);
    assert!(matches!(
        encode_res,
        Err(ProtoError::PayloadTooLarge { .. })
    ));
}

#[test]
fn test_wire_error_code_negative() {
    // Unknown future wire error codes degrade gracefully to Unknown(u8) (N6)
    for raw in [0x00u8, 0x0F, 0x42, 0xFF] {
        let code = WireErrorCode::from_u8(raw);
        assert_eq!(code, WireErrorCode::Unknown(raw));
        assert_eq!(code.as_u8(), raw);
        assert_eq!(code.name(), "E_UNKNOWN");
        assert!(!code.is_retryable());
        let encoded = encode_cbor(&code).unwrap();
        let decoded: WireErrorCode = decode_cbor(&encoded).unwrap();
        assert_eq!(decoded, WireErrorCode::Unknown(raw));
    }
}

#[test]
fn test_corpus_c6_adversarial_paths() {
    // Corpus C6: Adversarial paths (§7.7, §11.2)
    // 1. Empty path
    assert_eq!(validate_wire_path(""), Err(PathError::Shape));

    // 2. Absolute paths (leading slash)
    assert_eq!(validate_wire_path("/"), Err(PathError::Shape));
    assert_eq!(validate_wire_path("/etc/passwd"), Err(PathError::Shape));
    assert_eq!(validate_wire_path("/usr/local/bin"), Err(PathError::Shape));
    assert_eq!(validate_wire_path("//"), Err(PathError::Shape));
    assert_eq!(validate_wire_path("//smb/share"), Err(PathError::Shape));

    // 3. Trailing slashes
    assert_eq!(validate_wire_path("dir/"), Err(PathError::Component));
    assert_eq!(validate_wire_path("a/b/c/"), Err(PathError::Component));

    // 4. Double slashes (empty internal component)
    assert_eq!(validate_wire_path("a//b"), Err(PathError::Component));
    assert_eq!(validate_wire_path("dir///file"), Err(PathError::Component));

    // 5. Current directory traversal
    assert_eq!(validate_wire_path("."), Err(PathError::Component));
    assert_eq!(validate_wire_path("./dir"), Err(PathError::Component));
    assert_eq!(validate_wire_path("dir/."), Err(PathError::Component));
    assert_eq!(validate_wire_path("a/./b"), Err(PathError::Component));

    // 6. Parent directory traversal
    assert_eq!(validate_wire_path(".."), Err(PathError::Component));
    assert_eq!(validate_wire_path("../foo"), Err(PathError::Component));
    assert_eq!(validate_wire_path("foo/.."), Err(PathError::Component));
    assert_eq!(validate_wire_path("foo/../bar"), Err(PathError::Component));
    assert_eq!(
        validate_wire_path("a/b/../../c/d"),
        Err(PathError::Component)
    );

    // 7. Windows drive letters and UNC paths
    assert_eq!(validate_wire_path("C:"), Err(PathError::ForeignSeparator));
    assert_eq!(
        validate_wire_path("C:/foo"),
        Err(PathError::ForeignSeparator)
    );
    assert_eq!(
        validate_wire_path("c:/foo"),
        Err(PathError::ForeignSeparator)
    );
    assert_eq!(
        validate_wire_path("c:file.txt"),
        Err(PathError::ForeignSeparator)
    );
    assert_eq!(
        validate_wire_path("D:dir/file"),
        Err(PathError::ForeignSeparator)
    );
    assert_eq!(
        validate_wire_path("z:dir"),
        Err(PathError::ForeignSeparator)
    );

    // 8. Backslash separator
    assert_eq!(
        validate_wire_path("foo\\bar"),
        Err(PathError::ForeignSeparator)
    );
    assert_eq!(
        validate_wire_path("a/b\\c/d"),
        Err(PathError::ForeignSeparator)
    );
    assert_eq!(
        validate_wire_path("\\\\server\\share"),
        Err(PathError::ForeignSeparator)
    );

    // 9. Control characters (< 0x20 and 0x7F)
    assert_eq!(validate_wire_path("foo\x00bar"), Err(PathError::Control));
    assert_eq!(validate_wire_path("foo\x01bar"), Err(PathError::Control));
    assert_eq!(validate_wire_path("foo\x07bar"), Err(PathError::Control)); // Bell
    assert_eq!(validate_wire_path("foo\x08bar"), Err(PathError::Control)); // Backspace
    assert_eq!(validate_wire_path("foo\x09bar"), Err(PathError::Control)); // Tab
    assert_eq!(validate_wire_path("foo\x0abar"), Err(PathError::Control)); // LF
    assert_eq!(validate_wire_path("foo\x0dbar"), Err(PathError::Control)); // CR
    assert_eq!(validate_wire_path("foo\x1bbar"), Err(PathError::Control)); // Escape
    assert_eq!(validate_wire_path("foo\x1fbar"), Err(PathError::Control));
    assert_eq!(validate_wire_path("foo\x7fbar"), Err(PathError::Control)); // DEL
    assert_eq!(
        validate_wire_path("dir/sub\x00/file"),
        Err(PathError::Control)
    );

    // 10. Over-length component (> 255 bytes)
    let comp_255 = "a".repeat(255);
    assert!(validate_wire_path(&comp_255).is_ok());
    let comp_256 = "a".repeat(256);
    assert_eq!(validate_wire_path(&comp_256), Err(PathError::Component));
    let path_with_comp_256 = format!("dir/{comp_256}/file");
    assert_eq!(
        validate_wire_path(&path_with_comp_256),
        Err(PathError::Component)
    );

    // 11. Over-length total path (> 4096 bytes)
    let valid_long_path = "a/".repeat(2047) + "b"; // length = 2047 * 2 + 1 = 4095
    assert!(valid_long_path.len() <= 4096);
    // Depth check will trigger first if comps > 128
    // Let's create long path within depth 128
    let long_comp = "a".repeat(250);
    let deep_long = (0..16)
        .map(|_| long_comp.clone())
        .collect::<Vec<_>>()
        .join("/");
    assert!(deep_long.len() <= 4096);
    assert!(validate_wire_path(&deep_long).is_ok());

    let too_long_comps = (0..17)
        .map(|_| long_comp.clone())
        .collect::<Vec<_>>()
        .join("/"); // 17 * 250 + 16 = 4266 > 4096
    assert_eq!(validate_wire_path(&too_long_comps), Err(PathError::Shape));

    // 12. Excessive depth (> 128)
    let depth_128 = (0..128)
        .map(|i| format!("d{i}"))
        .collect::<Vec<_>>()
        .join("/");
    assert!(validate_wire_path(&depth_128).is_ok());

    let depth_129 = (0..129)
        .map(|i| format!("d{i}"))
        .collect::<Vec<_>>()
        .join("/");
    assert_eq!(validate_wire_path(&depth_129), Err(PathError::Depth));
}
