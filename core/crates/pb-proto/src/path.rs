// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Wire path validator for Peerbolt manifest entries.
//!
//! Defined in `docs/PLAN_V2.md` (§7.7 & Appendix B.6).
//! Every wire path is untrusted remote input and must pass validation
//! before any destination or storage processing.

use thiserror::Error;

use crate::limits::{MAX_COMPONENT_BYTES, MAX_PATH_BYTES, MAX_PATH_DEPTH};

/// Error returned when a wire path violates protocol safety invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PathError {
    /// The path violates overall shape constraints (empty, leading slash, or exceeds maximum length).
    #[error("path shape invalid: empty, leading slash, or exceeds {MAX_PATH_BYTES} bytes")]
    Shape,

    /// The path depth exceeds the maximum permitted depth.
    #[error("path depth exceeds maximum allowed of {MAX_PATH_DEPTH}")]
    Depth,

    /// A path component is invalid (empty, '.', '..', or exceeds maximum component length).
    #[error("component invalid: empty, '.', '..', or exceeds {MAX_COMPONENT_BYTES} bytes")]
    Component,

    /// A path component contains ASCII control characters (< 0x20 or 0x7F).
    #[error("control character found in component (< 0x20 or 0x7F)")]
    Control,

    /// A foreign separator or drive specifier was detected (backslash or drive prefix like 'C:').
    #[error("foreign separator or drive prefix detected ('\\' or drive letter)")]
    ForeignSeparator,
}

/// Validates an untrusted wire path according to §7.7 and Appendix B.6.
///
/// Rules:
/// 1. Path must not be empty.
/// 2. Path UTF-8 byte length must be <= 4096.
/// 3. Path must not start with `/`.
/// 4. Path components are split on `/`.
/// 5. Depth (component count) must be <= 128.
/// 6. Each component must not be empty (rejects `//` and trailing `/`).
/// 7. Each component must not be `.` or `..`.
/// 8. Each component byte length must be <= 255.
/// 9. Each component must not contain ASCII control characters (`< 0x20` or `0x7F`).
/// 10. Each component must not contain backslash `\` or Windows drive prefix (e.g. `C:`).
///
/// Returns the list of validated component string slices on success.
pub fn validate_wire_path(p: &str) -> Result<Vec<&str>, PathError> {
    if p.is_empty() || p.len() > MAX_PATH_BYTES || p.starts_with('/') {
        return Err(PathError::Shape);
    }

    let comps: Vec<&str> = p.split('/').collect();
    if comps.len() > MAX_PATH_DEPTH {
        return Err(PathError::Depth);
    }

    for c in &comps {
        if c.is_empty() || *c == "." || *c == ".." || c.len() > MAX_COMPONENT_BYTES {
            return Err(PathError::Component);
        }
        if c.chars().any(|ch| ch < '\u{20}' || ch == '\u{7f}') {
            return Err(PathError::Control);
        }
        let b = c.as_bytes();
        let drive = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
        if c.contains('\\') || drive {
            return Err(PathError::ForeignSeparator);
        }
    }

    Ok(comps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_paths() {
        assert_eq!(validate_wire_path("file.txt").unwrap(), vec!["file.txt"]);
        assert_eq!(
            validate_wire_path("dir/file.txt").unwrap(),
            vec!["dir", "file.txt"]
        );
        assert_eq!(
            validate_wire_path("a/b/c/d/e.png").unwrap(),
            vec!["a", "b", "c", "d", "e.png"]
        );
        assert_eq!(
            validate_wire_path("Unicode_äöü/日本語.txt").unwrap(),
            vec!["Unicode_äöü", "日本語.txt"]
        );
    }

    #[test]
    fn test_shape_errors() {
        assert_eq!(validate_wire_path(""), Err(PathError::Shape));
        assert_eq!(validate_wire_path("/"), Err(PathError::Shape));
        assert_eq!(validate_wire_path("/etc/passwd"), Err(PathError::Shape));
        let long_path = "a/".repeat(2048) + "b";
        assert_eq!(validate_wire_path(&long_path), Err(PathError::Shape));
    }

    #[test]
    fn test_component_errors() {
        assert_eq!(validate_wire_path("."), Err(PathError::Component));
        assert_eq!(validate_wire_path(".."), Err(PathError::Component));
        assert_eq!(validate_wire_path("a/./b"), Err(PathError::Component));
        assert_eq!(validate_wire_path("a/../b"), Err(PathError::Component));
        assert_eq!(validate_wire_path("a//b"), Err(PathError::Component));
        assert_eq!(validate_wire_path("a/b/"), Err(PathError::Component));
        let long_comp = "a".repeat(256);
        assert_eq!(validate_wire_path(&long_comp), Err(PathError::Component));
    }

    #[test]
    fn test_depth_errors() {
        let deep_path = (0..129)
            .map(|i| format!("d{i}"))
            .collect::<Vec<_>>()
            .join("/");
        assert_eq!(validate_wire_path(&deep_path), Err(PathError::Depth));

        let max_depth_path = (0..128)
            .map(|i| format!("d{i}"))
            .collect::<Vec<_>>()
            .join("/");
        assert!(validate_wire_path(&max_depth_path).is_ok());
    }

    #[test]
    fn test_control_character_errors() {
        assert_eq!(validate_wire_path("foo\x00bar"), Err(PathError::Control));
        assert_eq!(validate_wire_path("foo\x1fbar"), Err(PathError::Control));
        assert_eq!(validate_wire_path("foo\x7fbar"), Err(PathError::Control));
        assert_eq!(validate_wire_path("dir/foo\tbar"), Err(PathError::Control));
        assert_eq!(validate_wire_path("dir/foo\nbar"), Err(PathError::Control));
    }

    #[test]
    fn test_foreign_separator_and_drive() {
        assert_eq!(
            validate_wire_path("foo\\bar"),
            Err(PathError::ForeignSeparator)
        );
        assert_eq!(
            validate_wire_path("C:/foo"),
            Err(PathError::ForeignSeparator)
        );
        assert_eq!(
            validate_wire_path("c:/foo"),
            Err(PathError::ForeignSeparator)
        );
        assert_eq!(
            validate_wire_path("D:file.txt"),
            Err(PathError::ForeignSeparator)
        );
        assert_eq!(
            validate_wire_path("dir/E:sub"),
            Err(PathError::ForeignSeparator)
        );
    }
}
