// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use pb_proto::messages::CollisionPolicy;
use pb_storage::sanitize::{
    format_extended_win32_str, CollisionResolver, SafeRelativePath, TargetOsProfile,
};
use pb_storage::StorageError;

#[test]
fn test_corpus_c6_adversarial_paths() {
    // 1. Directory traversal rejected at wire gate
    assert!(SafeRelativePath::from_wire_path("../secret.txt", TargetOsProfile::Unix).is_err());
    assert!(SafeRelativePath::from_wire_path("foo/../bar", TargetOsProfile::Unix).is_err());
    assert!(SafeRelativePath::from_wire_path("foo/./bar", TargetOsProfile::Unix).is_err());

    // 2. Absolute paths and drive letters rejected at wire gate
    assert!(SafeRelativePath::from_wire_path("/etc/passwd", TargetOsProfile::Unix).is_err());
    assert!(SafeRelativePath::from_wire_path("C:foo.txt", TargetOsProfile::WindowsOrFat).is_err());
    assert!(SafeRelativePath::from_wire_path(r"foo\bar", TargetOsProfile::WindowsOrFat).is_err());

    // 3. NTFS colon alternate data streams sanitized on WindowsOrFat
    let p = SafeRelativePath::from_wire_path(
        "payload.exe:Zone.Identifier",
        TargetOsProfile::WindowsOrFat,
    )
    .unwrap();
    assert_eq!(p.as_str(), "payload.exe_Zone.Identifier");
    assert!(p.was_renamed());

    // 4. Reserved DOS device names masked on WindowsOrFat (bare and with extensions)
    let con_bare = SafeRelativePath::from_wire_path("CON", TargetOsProfile::WindowsOrFat).unwrap();
    assert_eq!(con_bare.as_str(), "CON_");
    assert!(con_bare.was_renamed());

    let con_ext =
        SafeRelativePath::from_wire_path("con.txt", TargetOsProfile::WindowsOrFat).unwrap();
    assert_eq!(con_ext.as_str(), "con_.txt");
    assert!(con_ext.was_renamed());

    let aux_multi =
        SafeRelativePath::from_wire_path("sub/AUX.tar.gz", TargetOsProfile::WindowsOrFat).unwrap();
    assert_eq!(aux_multi.as_str(), "sub/AUX_.tar.gz");
    assert!(aux_multi.was_renamed());

    let nul_file =
        SafeRelativePath::from_wire_path("Nul.png", TargetOsProfile::WindowsOrFat).unwrap();
    assert_eq!(nul_file.as_str(), "Nul_.png");

    let lpt1 = SafeRelativePath::from_wire_path("LPT1.dat", TargetOsProfile::WindowsOrFat).unwrap();
    assert_eq!(lpt1.as_str(), "LPT1_.dat");

    // On Unix profile, reserved DOS names are allowed unmodified
    let unix_con = SafeRelativePath::from_wire_path("con.txt", TargetOsProfile::Unix).unwrap();
    assert_eq!(unix_con.as_str(), "con.txt");
    assert!(!unix_con.was_renamed());

    // 5. Trailing dots and spaces stripped on WindowsOrFat
    let trailing =
        SafeRelativePath::from_wire_path("test... ", TargetOsProfile::WindowsOrFat).unwrap();
    assert_eq!(trailing.as_str(), "test");
    assert!(trailing.was_renamed());

    // All dots become "_"
    let all_dots = SafeRelativePath::from_wire_path("...", TargetOsProfile::WindowsOrFat).unwrap();
    assert_eq!(all_dots.as_str(), "_");
    assert!(all_dots.was_renamed());

    // 6. Bidirectional override controls replaced with '_' on disk and escaped in display
    let bidi_wire = "invoice\u{202E}cod.exe"; // RLO spoofing invoice[RLO]cod.exe
    let bidi_path = SafeRelativePath::from_wire_path(bidi_wire, TargetOsProfile::Unix).unwrap();
    assert_eq!(bidi_path.as_str(), "invoice_cod.exe");
    assert!(bidi_path.was_renamed());
    assert_eq!(bidi_path.display_escaped(), "invoice[RLO]cod.exe");

    let bidi_isolate = "report\u{2066}data.pdf"; // LRI
    let bidi_iso_path =
        SafeRelativePath::from_wire_path(bidi_isolate, TargetOsProfile::Unix).unwrap();
    assert_eq!(bidi_iso_path.as_str(), "report_data.pdf");
    assert_eq!(bidi_iso_path.display_escaped(), "report[LRI]data.pdf");

    // 7. Over-length components truncated while preserving extension and appending -<6hex>
    let stem = "A".repeat(250);
    let long_comp = format!("{stem}.txt"); // 254 bytes, valid on wire
    let long_path = SafeRelativePath::from_wire_path(&long_comp, TargetOsProfile::Unix).unwrap();
    assert_eq!(long_path.as_str(), long_comp);

    // Now test a 251-byte component on WindowsOrFat
    let mut big_comp = "a".repeat(240);
    big_comp.push_str(".toolongext"); // 251 bytes, passes gate 1 <= 255
    let p_long =
        SafeRelativePath::from_wire_path(&big_comp, TargetOsProfile::WindowsOrFat).unwrap();
    assert!(p_long.as_str().len() <= 255);
}

#[test]
fn test_corpus_c7_collision_resolution() {
    let mut resolver = CollisionResolver::new(false, true); // Case-insensitive + normalization-insensitive

    let path_a =
        SafeRelativePath::from_wire_path("Documents/Report.pdf", TargetOsProfile::Unix).unwrap();
    let res_a = resolver
        .resolve_path(&path_a, CollisionPolicy::AutoRename)
        .unwrap();
    assert_eq!(res_a.as_str(), "Documents/Report.pdf");
    assert!(!res_a.was_renamed());

    // 1. Case-insensitive collision: report.pdf vs Report.pdf
    let path_b =
        SafeRelativePath::from_wire_path("Documents/report.pdf", TargetOsProfile::Unix).unwrap();
    let res_b = resolver
        .resolve_path(&path_b, CollisionPolicy::AutoRename)
        .unwrap();
    assert_eq!(res_b.as_str(), "Documents/report (1).pdf");
    assert!(res_b.was_renamed());

    // Second collision
    let path_c =
        SafeRelativePath::from_wire_path("Documents/REPORT.PDF", TargetOsProfile::Unix).unwrap();
    let res_c = resolver
        .resolve_path(&path_c, CollisionPolicy::AutoRename)
        .unwrap();
    assert_eq!(res_c.as_str(), "Documents/REPORT (2).PDF");
    assert!(res_c.was_renamed());

    // 2. Skip policy on collision
    let path_d =
        SafeRelativePath::from_wire_path("Documents/report.pdf", TargetOsProfile::Unix).unwrap();
    let err = resolver
        .resolve_path(&path_d, CollisionPolicy::Skip)
        .unwrap_err();
    match err {
        StorageError::CollisionSkip(skipped) => {
            assert_eq!(skipped, "Documents/report.pdf");
        }
        other => panic!("expected CollisionSkip, got {other:?}"),
    }

    // 3. Overwrite policy on collision
    let path_e =
        SafeRelativePath::from_wire_path("Documents/report.pdf", TargetOsProfile::Unix).unwrap();
    let res_e = resolver
        .resolve_path(&path_e, CollisionPolicy::Overwrite)
        .unwrap();
    assert_eq!(res_e.as_str(), "Documents/report.pdf");

    // 4. Unicode NFC vs NFD collision
    // "café" in NFC (4 code points, 5 UTF-8 bytes: c, a, f, \u{00E9})
    // "café" in NFD (5 code points, 6 UTF-8 bytes: c, a, f, e, \u{0301})
    let mut unicode_resolver = CollisionResolver::new(true, true);
    let nfc_cafe = "caf\u{00E9}.txt";
    let nfd_cafe = "cafe\u{0301}.txt";

    let path_nfc = SafeRelativePath::from_wire_path(nfc_cafe, TargetOsProfile::Unix).unwrap();
    let res_nfc = unicode_resolver
        .resolve_path(&path_nfc, CollisionPolicy::AutoRename)
        .unwrap();
    assert_eq!(res_nfc.as_str(), nfc_cafe);

    let path_nfd = SafeRelativePath::from_wire_path(nfd_cafe, TargetOsProfile::Unix).unwrap();
    let res_nfd = unicode_resolver
        .resolve_path(&path_nfd, CollisionPolicy::AutoRename)
        .unwrap();
    // Because nfd was normalized to NFC at wire gate, it collides with nfc_cafe and gets auto-renamed
    assert_eq!(res_nfd.as_str(), "caf\u{00E9} (1).txt");
    assert!(res_nfd.was_renamed());
}

#[test]
fn test_windows_extended_path_helper() {
    assert_eq!(
        format_extended_win32_str(r"C:\Users\User\file.txt"),
        r"\\?\C:\Users\User\file.txt"
    );
    assert_eq!(
        format_extended_win32_str("C:/Users/User/file.txt"),
        r"\\?\C:\Users\User\file.txt"
    );
    assert_eq!(
        format_extended_win32_str(r"\\server\share\file.txt"),
        r"\\?\UNC\server\share\file.txt"
    );
    assert_eq!(
        format_extended_win32_str(r"\\?\C:\already_extended.txt"),
        r"\\?\C:\already_extended.txt"
    );
}

#[cfg(unix)]
#[test]
fn test_symlink_escape_rejected_by_storage_provider() {
    use pb_storage::sink::{DurabilityMode, LocalDirStorageProvider};
    use std::os::unix::fs::symlink;

    let outside = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    symlink(outside.path(), dst.path().join("escape_link")).unwrap();

    let provider = LocalDirStorageProvider::open(dst.path()).unwrap();
    let p = SafeRelativePath::from_wire_path("escape_link/pwn.txt", TargetOsProfile::Unix).unwrap();
    assert!(provider
        .create_sink(&p, 16, false, DurabilityMode::Safe)
        .is_err());
    assert!(!outside.path().join("pwn.txt").exists());
}
