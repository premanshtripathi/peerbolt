// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#![no_main]

use libfuzzer_sys::fuzz_target;
use pb_proto::frame::FrameHeader;

fuzz_target!(|data: &[u8]| {
    let _ = FrameHeader::decode_slice(data);
});

