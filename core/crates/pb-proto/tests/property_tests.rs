// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Property-based round-trip tests for pb-proto using proptest.

use proptest::prelude::*;

use pb_proto::frame::{FrameFlags, FrameHeader, FrameType, WireErrorCode};
use pb_proto::hello::{Hello, HelloIntent, TransportRole};
use pb_proto::limits::MAX_FRAME_PAYLOAD;
use pb_proto::messages::{
    decode_cbor, encode_cbor, CollisionPolicy, ControlMessage, DestinationInfo, Entry,
    EntryDisposition, EntryKind, ErrorPayload, FsCaps, Lane, ManifestAckPayload,
    ManifestPagePayload, Offer, OfferFeatures, OfferLimits, OfferReply, OfferReplyFeatures,
    OfferSummary, PackDesc, PerEntryDisposition, SessionEndPayload, SkipReason,
};

fn arb_hello() -> impl Strategy<Value = Hello> {
    (1u16..=100, 0u16..=50, any::<bool>()).prop_flat_map(|(min, delta, is_dialer)| {
        let max = min + delta;
        let role = if is_dialer {
            TransportRole::Dialer
        } else {
            TransportRole::Listener
        };

        let sas_strat = if role == TransportRole::Listener {
            Just([0u8; 32]).boxed()
        } else {
            any::<[u8; 32]>().boxed()
        };

        let intent_strat = prop_oneof![
            Just(HelloIntent::Normal),
            Just(HelloIntent::QrPair),
            Just(HelloIntent::JoinData),
            Just(HelloIntent::RejoinControl),
        ];

        (
            Just(min),
            Just(max),
            Just(role),
            any::<u8>(),
            any::<u16>(),
            intent_strat,
            sas_strat,
            any::<[u8; 16]>(),
        )
            .prop_map(
                move |(
                    proto_min,
                    proto_max,
                    role,
                    cipher_caps,
                    feature_bits,
                    intent,
                    sas_commit,
                    hint,
                )| {
                    Hello {
                        proto_min,
                        proto_max,
                        role,
                        cipher_caps,
                        feature_bits,
                        intent,
                        sas_commit,
                        hint,
                    }
                },
            )
    })
}

fn arb_frame_type() -> impl Strategy<Value = FrameType> {
    prop_oneof![
        Just(FrameType::Offer),
        Just(FrameType::OfferReply),
        Just(FrameType::ManifestPage),
        Just(FrameType::ManifestAck),
        Just(FrameType::ManifestEnd),
        Just(FrameType::FileChunk),
        Just(FrameType::PackBlock),
        Just(FrameType::SegmentEnd),
        Just(FrameType::PackEnd),
        Just(FrameType::FileEnd),
        Just(FrameType::UnitCommit),
        Just(FrameType::SegmentNack),
        Just(FrameType::FileVerified),
        Just(FrameType::Control),
        Just(FrameType::Ping),
        Just(FrameType::Pong),
        Just(FrameType::Error),
        Just(FrameType::SessionEnd),
        (0xE0u8..=0xEFu8).prop_map(FrameType::Extension),
    ]
}

fn arb_frame_header() -> impl Strategy<Value = FrameHeader> {
    (
        arb_frame_type(),
        0u8..=7, // only valid bits 0, 1, 2
        any::<u32>(),
        any::<u64>(),
        0u32..=MAX_FRAME_PAYLOAD,
    )
        .prop_map(|(ty, raw_flags, unit_id, offset, len)| FrameHeader {
            ty,
            flags: FrameFlags::from_bits(raw_flags).unwrap(),
            unit_id,
            offset,
            len,
        })
}

fn arb_wire_error_code() -> impl Strategy<Value = WireErrorCode> {
    prop_oneof![
        Just(WireErrorCode::Protocol),
        Just(WireErrorCode::Version),
        Just(WireErrorCode::Auth),
        Just(WireErrorCode::Rejected),
        Just(WireErrorCode::Busy),
        Just(WireErrorCode::NoSpace),
        Just(WireErrorCode::PathInvalid),
        Just(WireErrorCode::Limit),
        Just(WireErrorCode::HashMismatch),
        Just(WireErrorCode::Io),
        Just(WireErrorCode::Cancelled),
        Just(WireErrorCode::Timeout),
        Just(WireErrorCode::SourceChanged),
        Just(WireErrorCode::Unsupported),
        Just(WireErrorCode::Unknown(0x42)),
        Just(WireErrorCode::Unknown(0xFF)),
    ]
}

fn arb_control_message() -> impl Strategy<Value = ControlMessage> {
    prop_oneof![
        Just(ControlMessage::Pause),
        Just(ControlMessage::Resume),
        (any::<bool>(), proptest::option::of("[a-zA-Z0-9 ]{0,30}")).prop_map(
            |(delete_partial, reason)| ControlMessage::Cancel {
                delete_partial,
                reason,
            }
        ),
        proptest::collection::vec(
            "[0-9]{1,3}\\.[0-9]{1,3}\\.[0-9]{1,3}\\.[0-9]{1,3}:[0-9]{4,5}",
            0..4
        )
        .prop_map(|addresses| ControlMessage::LinkHint { addresses }),
    ]
}

fn arb_offer() -> impl Strategy<Value = Offer> {
    (
        any::<[u8; 16]>(),
        proptest::collection::vec("[a-zA-Z0-9_.-]{1,30}", 0..10),
        any::<u64>(),
        any::<u64>(),
        any::<u64>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(
                offer_id,
                root_names,
                files_est,
                dirs_est,
                bytes_est,
                estimate_final,
                has_executables_hint,
                zstd,
                packs,
            )| {
                Offer {
                    offer_id,
                    summary: OfferSummary {
                        root_names,
                        files_est,
                        dirs_est,
                        bytes_est,
                        estimate_final,
                        has_executables_hint,
                    },
                    features: OfferFeatures {
                        zstd,
                        packs,
                        clipboard: false,
                    },
                }
            },
        )
}

fn arb_offer_reply() -> impl Strategy<Value = OfferReply> {
    (
        any::<bool>(),
        proptest::option::of(arb_wire_error_code()),
        proptest::option::of((
            prop_oneof![
                Just(CollisionPolicy::AutoRename),
                Just(CollisionPolicy::Overwrite),
                Just(CollisionPolicy::Skip),
            ],
            any::<u64>(),
            any::<u64>(),
            any::<bool>(),
            any::<bool>(),
        )),
        proptest::option::of((any::<u64>(), any::<u16>())),
        any::<bool>(),
    )
        .prop_map(|(accept, reject_reason, dest_tuple, limits_tuple, zstd)| {
            let dest = dest_tuple.map(
                |(
                    collision_policy,
                    free_bytes,
                    max_file_size,
                    case_sensitive,
                    normalization_insensitive,
                )| {
                    DestinationInfo {
                        collision_policy,
                        free_bytes,
                        fs: FsCaps {
                            max_file_size,
                            case_sensitive,
                            normalization_insensitive,
                        },
                    }
                },
            );

            let limits = limits_tuple.map(|(max_entries, max_depth)| OfferLimits {
                max_entries,
                max_depth,
            });

            OfferReply {
                accept,
                reject_reason,
                dest,
                limits,
                features: OfferReplyFeatures { zstd },
            }
        })
}

fn arb_entry_disposition() -> impl Strategy<Value = EntryDisposition> {
    prop_oneof![
        Just(EntryDisposition::New),
        proptest::collection::vec(any::<u8>(), 0..16)
            .prop_map(|bitmap| EntryDisposition::Resume { bitmap }),
        prop_oneof![Just(SkipReason::Identical), Just(SkipReason::Exists)]
            .prop_map(EntryDisposition::Skip),
        arb_wire_error_code().prop_map(EntryDisposition::Reject),
    ]
}

fn arb_manifest_ack() -> impl Strategy<Value = ManifestAckPayload> {
    (
        any::<u32>(),
        proptest::collection::vec(
            (any::<u32>(), arb_entry_disposition()).prop_map(|(entry_id, disposition)| {
                PerEntryDisposition {
                    entry_id,
                    disposition,
                }
            }),
            0..10,
        ),
    )
        .prop_map(|(page_no, dispositions)| ManifestAckPayload {
            page_no,
            dispositions,
        })
}

fn arb_entry() -> impl Strategy<Value = Entry> {
    (
        any::<u32>(),
        prop_oneof![Just(EntryKind::File), Just(EntryKind::Dir)],
        "[a-zA-Z0-9_/.-]{1,50}",
        any::<u64>(),
        any::<i64>(),
        any::<u16>(),
        prop_oneof![Just(Lane::Segmented), Just(Lane::Pack)],
    )
        .prop_map(|(id, kind, path, size, mtime_ns, mode_flags, lane)| Entry {
            id,
            kind,
            path,
            size,
            mtime_ns,
            mode_flags,
            lane,
        })
}

fn arb_manifest_page() -> impl Strategy<Value = ManifestPagePayload> {
    (
        any::<u32>(),
        proptest::collection::vec(arb_entry(), 0..8),
        proptest::collection::vec(
            (
                any::<u32>(),
                proptest::collection::vec(any::<u32>(), 0..5),
                any::<u64>(),
            )
                .prop_map(|(pack_id, members, total_bytes)| PackDesc {
                    pack_id,
                    members,
                    total_bytes,
                }),
            0..4,
        ),
    )
        .prop_map(|(page_no, entries, packs)| ManifestPagePayload {
            page_no,
            entries,
            packs,
        })
}

proptest! {
    #[test]
    fn prop_hello_roundtrip(hello in arb_hello()) {
        let encoded = hello.encode();
        prop_assert_eq!(encoded.len(), 64);
        let decoded = Hello::decode(&encoded).expect("decode failed");
        prop_assert_eq!(decoded, hello);
    }

    #[test]
    fn prop_frame_header_roundtrip(header in arb_frame_header()) {
        let encoded = header.encode();
        prop_assert_eq!(encoded.len(), 20);
        let decoded = FrameHeader::decode(&encoded).expect("decode failed");
        prop_assert_eq!(decoded, header);
    }

    #[test]
    fn prop_control_message_roundtrip(msg in arb_control_message()) {
        let encoded = encode_cbor(&msg).expect("encode cbor failed");
        let decoded: ControlMessage = decode_cbor(&encoded).expect("decode cbor failed");
        prop_assert_eq!(decoded, msg);
    }

    #[test]
    fn prop_offer_roundtrip(offer in arb_offer()) {
        let encoded = encode_cbor(&offer).expect("encode cbor failed");
        let decoded: Offer = decode_cbor(&encoded).expect("decode cbor failed");
        prop_assert_eq!(decoded, offer);
    }

    #[test]
    fn prop_offer_reply_roundtrip(reply in arb_offer_reply()) {
        let encoded = encode_cbor(&reply).expect("encode cbor failed");
        let decoded: OfferReply = decode_cbor(&encoded).expect("decode cbor failed");
        prop_assert_eq!(decoded, reply);
    }

    #[test]
    fn prop_manifest_ack_roundtrip(ack in arb_manifest_ack()) {
        let encoded = encode_cbor(&ack).expect("encode cbor failed");
        let decoded: ManifestAckPayload = decode_cbor(&encoded).expect("decode cbor failed");
        prop_assert_eq!(decoded, ack);
    }

    #[test]
    fn prop_manifest_page_roundtrip(page in arb_manifest_page()) {
        let encoded = encode_cbor(&page).expect("encode cbor failed");
        let decoded: ManifestPagePayload = decode_cbor(&encoded).expect("decode cbor failed");
        prop_assert_eq!(decoded, page);
    }

    #[test]
    fn prop_error_payload_roundtrip(code in arb_wire_error_code(), detail in "[a-zA-Z0-9 ]{0,50}") {
        let payload = ErrorPayload { code, detail };
        let encoded = encode_cbor(&payload).expect("encode failed");
        let decoded: ErrorPayload = decode_cbor(&encoded).expect("decode failed");
        prop_assert_eq!(decoded, payload);
    }

    #[test]
    fn prop_session_end_roundtrip(files_transferred in any::<u64>(), bytes_transferred in any::<u64>(), failures in any::<u64>()) {
        let payload = SessionEndPayload { files_transferred, bytes_transferred, failures };
        let encoded = encode_cbor(&payload).expect("encode failed");
        let decoded: SessionEndPayload = decode_cbor(&encoded).expect("decode failed");
        prop_assert_eq!(decoded, payload);
    }
}
