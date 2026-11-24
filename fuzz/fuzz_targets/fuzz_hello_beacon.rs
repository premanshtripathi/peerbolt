#![no_main]

use libfuzzer_sys::fuzz_target;
use ss_proto::beacon::Beacon;
use ss_proto::hello::Hello;

fuzz_target!(|data: &[u8]| {
    let _ = Hello::decode_slice(data);
    let _ = Beacon::decode_slice(data);
});

