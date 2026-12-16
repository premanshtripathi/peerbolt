// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#![no_main]

use libfuzzer_sys::fuzz_target;
use pb_proto::decode_cbor;
use pb_proto::frame::FrameHeader;
use pb_proto::messages::{
    ControlMessage, ManifestAckPayload, ManifestPagePayload, Offer, OfferReply,
};

fuzz_target!(|data: &[u8]| {
    let _ = FrameHeader::decode_slice(data);
    let _: Result<ManifestPagePayload, _> = decode_cbor(data);
    let _: Result<ManifestAckPayload, _> = decode_cbor(data);
    let _: Result<Offer, _> = decode_cbor(data);
    let _: Result<OfferReply, _> = decode_cbor(data);
    let _: Result<ControlMessage, _> = decode_cbor(data);
});
