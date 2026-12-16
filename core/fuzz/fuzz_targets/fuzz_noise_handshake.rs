// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

#![no_main]

use libfuzzer_sys::fuzz_target;
use pb_crypto::identity::IdentityKeyPair;
use pb_crypto::noise::{ControlListenerHandshake, DataListenerHandshake};
use pb_proto::hello::CipherSuite;

fuzz_target!(|data: &[u8]| {
    if let Ok(id) = IdentityKeyPair::from_secret_bytes([0x24u8; 32]) {
        if let Ok(mut ctrl) = ControlListenerHandshake::new(
            id.secret_key(),
            CipherSuite::ChaCha20Poly1305,
            b"fuzz-control-prologue",
            [0xAAu8; 32],
        ) {
            let _ = ctrl.read_msg1(data);
        }
    }

    if let Ok(mut data_hs) = DataListenerHandshake::new(
        CipherSuite::ChaCha20Poly1305,
        &[0xBBu8; 32],
        b"fuzz-data-prologue",
    ) {
        let _ = data_hs.read_msg1(data);
    }
});
