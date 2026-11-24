use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn get_workspace_crates_dir() -> PathBuf {
    // Current test file runs with CARGO_MANIFEST_DIR = <workspace>/core/crates/ss-ffi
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
        "ss-proto",
        "ss-crypto",
        "ss-storage",
        "ss-net",
        "ss-transfer",
        "ss-core",
        "ss-testkit",
        "ss-cli",
        "ss-ffi",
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

        // Rule 1: No crate depends upward on `ss-ffi` or `ss-cli` in [dependencies] (§3.3)
        assert!(
            !deps.contains("ss-ffi"),
            "Crate '{crate_name}' must not depend upward on 'ss-ffi'"
        );
        assert!(
            !deps.contains("ss-cli"),
            "Crate '{crate_name}' must not depend upward on 'ss-cli'"
        );

        match *crate_name {
            "ss-proto" => {
                // Rule 2: ss-proto is the leaf zero-I/O crate: no tokio, no ss-* deps (§3.3)
                assert!(
                    !deps.contains("tokio"),
                    "ss-proto must enforce Zero-I/O rule and not depend on tokio"
                );
                for d in &deps {
                    assert!(
                        !d.starts_with("ss-"),
                        "ss-proto must be leaf crate and not depend on {d}"
                    );
                }
            }
            "ss-transfer" => {
                // Rule 3: ss-transfer does NOT depend on ss-net (§3.3 & §7.2)
                assert!(
                    !deps.contains("ss-net"),
                    "ss-transfer must strictly depend on stream abstraction, NOT ss-net"
                );
                assert!(
                    !deps.contains("ss-core"),
                    "ss-transfer must not depend upward on ss-core"
                );
            }
            _ => {}
        }
    }
}
