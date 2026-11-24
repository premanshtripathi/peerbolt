#![no_main]

use libfuzzer_sys::fuzz_target;
use ss_proto::frame::FrameHeader;

fuzz_target!(|data: &[u8]| {
    let _ = FrameHeader::decode_slice(data);
});

