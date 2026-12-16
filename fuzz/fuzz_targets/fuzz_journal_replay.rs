// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#![no_main]

use libfuzzer_sys::fuzz_target;
use pb_storage::journal::Journal;
use std::io::Write;
use tempfile::NamedTempFile;

fuzz_target!(|data: &[u8]| {
    if let Ok(mut tmp) = NamedTempFile::new() {
        if tmp.write_all(data).is_ok() && tmp.flush().is_ok() {
            let _ = Journal::replay(tmp.path());
        }
    }
});

