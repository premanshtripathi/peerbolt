// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn get_workspace_crates_dir() -> PathBuf {
    // Current test file runs with CARGO_MANIFEST_DIR = <workspace>/core/crates/pb-ffi
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
    let path = Path::new(&manifest_dir).join("..");
    path.canonicalize()
        .expect("canonicalize core/crates directory")
}

fn parse_dependencies_section(cargo_toml_content: &str) -> HashSet<String> {
    let mut deps = HashSet::new();
    let mut in_deps = false;

    for line in cargo_toml_content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_deps = trimmed == "[dependencies]";
            continue;
        }

        if in_deps && !trimmed.is_empty() && !trimmed.starts_with('#') {
            if let Some((dep_name, _)) = trimmed.split_once('=') {
                deps.insert(dep_name.trim().to_string());
            }
        }
    }

    deps
}

#[test]
fn test_workspace_dependency_graph_enforcement() {
    let crates_dir = get_workspace_crates_dir();
    let expected_crates = [
        "pb-proto",
        "pb-crypto",
        "pb-storage",
        "pb-net",
        "pb-transfer",
        "pb-core",
        "pb-testkit",
        "pb-cli",
        "pb-ffi",
    ];

    let mut found_crates = Vec::new();
    for entry in fs::read_dir(&crates_dir).expect("read crates dir") {
        let entry = entry.expect("valid entry");
        let path = entry.path();
        if path.is_dir() && path.join("Cargo.toml").exists() {
            let crate_name = path.file_name().unwrap().to_string_lossy().to_string();
            found_crates.push(crate_name);
        }
    }

    // Verify all 9 crates exist
    assert_eq!(found_crates.len(), 9);
    for expected in &expected_crates {
        assert!(
            found_crates.contains(&expected.to_string()),
            "Missing crate: {expected}"
        );
    }

    // Parse dependencies for each crate
    for crate_name in &expected_crates {
        let cargo_path = crates_dir.join(crate_name).join("Cargo.toml");
        let content = fs::read_to_string(&cargo_path).expect("read Cargo.toml");
        let deps = parse_dependencies_section(&content);

        // Rule 1: No crate depends upward on `pb-ffi` or `pb-cli` in [dependencies] (§3.3)
        assert!(
            !deps.contains("pb-ffi"),
            "Crate '{crate_name}' must not depend upward on 'pb-ffi'"
        );
        assert!(
            !deps.contains("pb-cli"),
            "Crate '{crate_name}' must not depend upward on 'pb-cli'"
        );

        match *crate_name {
            "pb-proto" => {
                // Rule 2: pb-proto is the leaf zero-I/O crate: no tokio, no pb-* deps (§3.3)
                assert!(
                    !deps.contains("tokio"),
                    "pb-proto must enforce Zero-I/O rule and not depend on tokio"
                );
                for d in &deps {
                    assert!(
                        !d.starts_with("pb-"),
                        "pb-proto must be leaf crate and not depend on {d}"
                    );
                }
            }
            "pb-transfer" => {
                // Rule 3: pb-transfer does NOT depend on pb-net (§3.3 & §7.2)
                assert!(
                    !deps.contains("pb-net"),
                    "pb-transfer must strictly depend on stream abstraction, NOT pb-net"
                );
                assert!(
                    !deps.contains("pb-core"),
                    "pb-transfer must not depend upward on pb-core"
                );
            }
            _ => {}
        }
    }
}
