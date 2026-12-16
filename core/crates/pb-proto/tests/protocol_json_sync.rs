// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Sync verification test asserting `docs/protocol.json` matches `pb-proto` 100%.
//!
//! Normative implementation of `docs/PLAN_V2.md` (§6.16 & Appendix D.5).
//! If `docs/protocol.json` and `pb-proto` constants/frames ever drift, this test fails immediately!

use std::path::PathBuf;

use pb_proto::frame::{FrameFlags, FrameHeader, FrameType};
use pb_proto::limits::*;

fn decode_hex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0, "Hex string length must be even");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}

#[test]
fn test_protocol_json_sync_and_worked_example() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let json_path = manifest_dir.join("../../../docs/protocol.json");
    assert!(
        json_path.exists(),
        "protocol.json must exist at {}",
        json_path.display()
    );

    let content = std::fs::read_to_string(&json_path)
        .unwrap_or_else(|e| panic!("Failed to read {}: {e}", json_path.display()));
    let v: serde_json::Value =
        serde_json::from_str(&content).expect("docs/protocol.json must be valid JSON");

    // 1. General constants
    assert_eq!(v["proto_version"].as_u64().unwrap(), PROTO_VERSION as u64);
    assert_eq!(v["hello_magic"].as_str().unwrap().as_bytes(), &HELLO_MAGIC);
    assert_eq!(v["hello_len"].as_u64().unwrap(), HELLO_LEN as u64);
    assert_eq!(
        v["beacon_magic"].as_str().unwrap().as_bytes(),
        &BEACON_MAGIC
    );
    assert_eq!(v["max_beacon_len"].as_u64().unwrap(), MAX_BEACON_LEN as u64);
    assert_eq!(
        v["default_tcp_port"].as_u64().unwrap(),
        DEFAULT_TCP_PORT as u64
    );
    assert_eq!(
        v["beacon_udp_port"].as_u64().unwrap(),
        BEACON_UDP_PORT as u64
    );
    assert_eq!(v["mdns_udp_port"].as_u64().unwrap(), MDNS_UDP_PORT as u64);

    // 2. Limits
    let limits = &v["limits"];
    assert_eq!(
        limits["max_record_ciphertext"].as_u64().unwrap(),
        MAX_RECORD_CIPHERTEXT as u64
    );
    assert_eq!(
        limits["aead_tag_len"].as_u64().unwrap(),
        AEAD_TAG_LEN as u64
    );
    assert_eq!(
        limits["max_record_plaintext"].as_u64().unwrap(),
        MAX_RECORD_PLAINTEXT as u64
    );
    assert_eq!(
        limits["frame_header_len"].as_u64().unwrap(),
        FRAME_HEADER_LEN as u64
    );
    assert_eq!(
        limits["max_frame_payload"].as_u64().unwrap(),
        MAX_FRAME_PAYLOAD as u64
    );
    assert_eq!(limits["segment_len"].as_u64().unwrap(), SEGMENT_LEN);
    assert_eq!(
        limits["pack_threshold_len"].as_u64().unwrap(),
        PACK_THRESHOLD_LEN
    );
    assert_eq!(limits["pack_target_len"].as_u64().unwrap(), PACK_TARGET_LEN);
    assert_eq!(
        limits["pack_hard_cap_len"].as_u64().unwrap(),
        PACK_HARD_CAP_LEN
    );
    assert_eq!(
        limits["max_pack_members"].as_u64().unwrap(),
        MAX_PACK_MEMBERS as u64
    );
    assert_eq!(
        limits["max_manifest_page_entries"].as_u64().unwrap(),
        MAX_MANIFEST_PAGE_ENTRIES as u64
    );
    assert_eq!(
        limits["max_control_payload"].as_u64().unwrap(),
        MAX_CONTROL_PAYLOAD as u64
    );
    assert_eq!(
        limits["max_path_bytes"].as_u64().unwrap(),
        MAX_PATH_BYTES as u64
    );
    assert_eq!(
        limits["max_component_bytes"].as_u64().unwrap(),
        MAX_COMPONENT_BYTES as u64
    );
    assert_eq!(
        limits["max_path_depth"].as_u64().unwrap(),
        MAX_PATH_DEPTH as u64
    );
    assert_eq!(
        limits["max_beacon_name_len"].as_u64().unwrap(),
        MAX_BEACON_NAME_LEN as u64
    );
    assert_eq!(
        limits["max_data_connections"].as_u64().unwrap(),
        MAX_DATA_CONNECTIONS as u64
    );
    assert_eq!(
        limits["max_manifest_ahead_pages"].as_u64().unwrap(),
        MAX_MANIFEST_AHEAD_PAGES as u64
    );
    assert_eq!(
        limits["max_manifest_window_pages"].as_u64().unwrap(),
        MAX_MANIFEST_WINDOW_PAGES as u64
    );
    assert_eq!(
        limits["reconnect_window_secs"].as_u64().unwrap(),
        RECONNECT_WINDOW_SECS
    );

    // 3. Frames registry
    let frames = v["frames"].as_array().expect("frames array");
    assert_eq!(
        frames.len(),
        18,
        "All 18 normative frame types must be registered"
    );

    for frame_entry in frames {
        let code = frame_entry["code"].as_u64().unwrap() as u8;
        let hex_str = frame_entry["hex"].as_str().unwrap();
        let expected_hex = format!("0x{:02X}", code);
        assert_eq!(hex_str, expected_hex);

        let parsed_type = FrameType::from_u8(code)
            .unwrap_or_else(|e| panic!("pb-proto must parse code 0x{code:02X}: {e}"));
        assert_eq!(parsed_type.as_u8(), code);

        let name = frame_entry["name"].as_str().unwrap();
        let expected_name = match parsed_type {
            FrameType::Offer => "OFFER",
            FrameType::OfferReply => "OFFER_REPLY",
            FrameType::ManifestPage => "MANIFEST_PAGE",
            FrameType::ManifestAck => "MANIFEST_ACK",
            FrameType::ManifestEnd => "MANIFEST_END",
            FrameType::FileChunk => "FILE_CHUNK",
            FrameType::PackBlock => "PACK_BLOCK",
            FrameType::SegmentEnd => "SEGMENT_END",
            FrameType::PackEnd => "PACK_END",
            FrameType::FileEnd => "FILE_END",
            FrameType::UnitCommit => "UNIT_COMMIT",
            FrameType::SegmentNack => "SEGMENT_NACK",
            FrameType::FileVerified => "FILE_VERIFIED",
            FrameType::Control => "CONTROL",
            FrameType::Ping => "PING",
            FrameType::Pong => "PONG",
            FrameType::Error => "ERROR",
            FrameType::SessionEnd => "SESSION_END",
            FrameType::Extension(_) => "EXTENSION",
        };
        assert_eq!(name, expected_name);
    }

    // 4. Worked example verification (Appendix D.3)
    let worked_hex = v["worked_example"]["hex"].as_str().unwrap();
    assert_eq!(worked_hex, "100000000000002A000000000080000000400000");

    let raw_bytes = decode_hex(worked_hex);
    assert_eq!(raw_bytes.len(), FRAME_HEADER_LEN);

    let raw_array: [u8; FRAME_HEADER_LEN] = raw_bytes.clone().try_into().unwrap();
    let header = FrameHeader::decode(&raw_array).expect("FrameHeader must decode worked example");

    assert_eq!(header.ty, FrameType::FileChunk);
    assert_eq!(header.flags, FrameFlags::empty());
    assert_eq!(header.unit_id, 42);
    assert_eq!(header.offset, 8 * 1024 * 1024); // 8 MiB
    assert_eq!(header.len, 4 * 1024 * 1024); // 4 MiB

    // Also re-encode and ensure roundtrip hex matches exactly
    let out_bytes = header.encode();
    let reencoded_hex: String = out_bytes.iter().map(|b| format!("{b:02X}")).collect();
    assert_eq!(reencoded_hex, worked_hex);
}
