#![no_main]

use libfuzzer_sys::fuzz_target;
use ss_proto::decode_cbor;
use ss_proto::frame::FrameHeader;
use ss_proto::messages::{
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
