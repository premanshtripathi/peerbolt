// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#![no_main]

use libfuzzer_sys::fuzz_target;
use pb_proto::beacon::Beacon;
use pb_proto::hello::Hello;

fuzz_target!(|data: &[u8]| {
    let _ = Hello::decode_slice(data);
    let _ = Beacon::decode_slice(data);
});

