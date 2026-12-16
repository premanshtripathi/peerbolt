// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#![no_main]

use libfuzzer_sys::fuzz_target;
use pb_transfer::compress::decompress_bounded;

fuzz_target!(|data: &[u8]| {
    if data.len() < 4 {
        return;
    }
    let raw_expected = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
    // Cap expected size at 4 MiB so fuzzer never OOMs on valid sparse allocations.
    let expected = raw_expected % (4 * 1024 * 1024 + 1);
    let _ = decompress_bounded(&data[4..], expected);
});
