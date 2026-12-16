// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_NDK_ANDROID_PLATFORM");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        if let Ok(plat_str) = std::env::var("CARGO_NDK_ANDROID_PLATFORM") {
            if let Ok(plat) = plat_str.parse::<u32>() {
                assert!(
                    plat >= 23,
                    "Android build requires API level >= 23 for android_setsocknetwork (got {plat}). Pass `--platform 24` or set CARGO_NDK_PLATFORM=24."
                );
            }
        }
        println!("cargo:rustc-link-lib=android");
    }
}
