// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Normative path and filename sanitizer per `docs/ARCHITECTURE.md`
//!
//! Enforces wire path validation, Unicode NFC normalization, OS-specific forbidden
//! character replacement, DOS/Win32 reserved name masking, trailing space/dot stripping,
//! bidirectional override protection, and collision resolution.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

use pb_proto::messages::CollisionPolicy;
use pb_proto::path::validate_wire_path;

use crate::error::StorageError;

/// Target operating system or filesystem profile for sanitization rules (§7.7 Rule 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetOsProfile {
    /// Windows NTFS or FAT32/exFAT filesystems (strict character set, reserved DOS names).
    WindowsOrFat,
    /// macOS APFS or HFS+ filesystems (forbids `:` and `/`, normalization-insensitive).
    MacOs,
    /// POSIX Unix filesystems (Linux, Android, iOS; forbids `/` and NUL).
    Unix,
}

impl TargetOsProfile {
    /// Detects the native OS profile for the current platform.
    #[must_use]
    pub const fn native() -> Self {
        #[cfg(any(windows, target_os = "android"))]
        {
            Self::WindowsOrFat
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(not(any(windows, target_os = "android", target_os = "macos")))]
        {
            Self::Unix
        }
    }
}

/// Sanitized and validated relative path safe for filesystem operations (§7.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafeRelativePath {
    original_wire_path: String,
    sanitized_components: Vec<String>,
    relative_path_str: String,
    relative_path_buf: PathBuf,
    was_renamed: bool,
}

impl SafeRelativePath {
    /// Validates and sanitizes a raw wire path for the target OS profile.
    ///
    /// # Errors
    /// Returns `StorageError::Path` if the raw wire path violates protocol rules (§7.7 Rules 1–3).
    pub fn from_wire_path(
        raw_wire_path: &str,
        profile: TargetOsProfile,
    ) -> Result<Self, StorageError> {
        // Gate 1: Wire validation per pb-proto rules.
        validate_wire_path(raw_wire_path).map_err(StorageError::Path)?;

        // Gate 2: NFC normalization per §7.7 Rule 1.
        let nfc_normalized: String = raw_wire_path.nfc().collect();

        let raw_components: Vec<&str> = nfc_normalized.split('/').collect();
        let mut sanitized_components = Vec::with_capacity(raw_components.len());
        let mut was_renamed = false;

        for comp in &raw_components {
            let (sanitized, renamed) = sanitize_component(comp, profile);
            if renamed {
                was_renamed = true;
            }
            sanitized_components.push(sanitized);
        }

        let relative_path_str = sanitized_components.join("/");
        let mut relative_path_buf = PathBuf::new();
        for comp in &sanitized_components {
            relative_path_buf.push(comp);
        }

        Ok(Self {
            original_wire_path: raw_wire_path.to_string(),
            sanitized_components,
            relative_path_str,
            relative_path_buf,
            was_renamed,
        })
    }

    /// Creates a SafeRelativePath directly from already-sanitized components (internal/resolver).
    pub(crate) fn from_components_internal(
        original: String,
        components: Vec<String>,
        renamed: bool,
    ) -> Self {
        let relative_path_str = components.join("/");
        let mut relative_path_buf = PathBuf::new();
        for comp in &components {
            relative_path_buf.push(comp);
        }
        Self {
            original_wire_path: original,
            sanitized_components: components,
            relative_path_str,
            relative_path_buf,
            was_renamed: renamed,
        }
    }

    /// Whether any path component was modified from the original wire path.
    #[must_use]
    pub const fn was_renamed(&self) -> bool {
        self.was_renamed
    }

    /// The original unmodified wire path.
    #[must_use]
    pub fn original_wire_path(&self) -> &str {
        &self.original_wire_path
    }

    /// The sanitized relative path as a string (separated by `/`).
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.relative_path_str
    }

    /// The sanitized relative path as a standard `Path`.
    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.relative_path_buf
    }

    /// Slice of sanitized path components.
    #[must_use]
    pub fn components(&self) -> &[String] {
        &self.sanitized_components
    }

    /// Returns a safely escaped representation of the original wire path suitable
    /// for UI display without risk of bidirectional spoofing or control character injection (§7.7 Rule 5).
    #[must_use]
    pub fn display_escaped(&self) -> String {
        escape_for_display(&self.original_wire_path)
    }
}

/// Sanitizes a single filename component for a given OS profile.
fn sanitize_component(raw: &str, profile: TargetOsProfile) -> (String, bool) {
    let mut modified = false;
    let mut s = String::with_capacity(raw.len());

    // 1. Character-by-character filtering (forbidden chars & bidi controls).
    for ch in raw.chars() {
        // Replace bidirectional override controls U+202A..=U+202E and U+2066..=U+2069 with `_`.
        if matches!(ch, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}') {
            s.push('_');
            modified = true;
            continue;
        }

        let is_forbidden = match profile {
            TargetOsProfile::WindowsOrFat => {
                matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                    || ch < '\u{20}'
                    || ch == '\u{7f}'
            }
            TargetOsProfile::MacOs => matches!(ch, ':' | '/'),
            TargetOsProfile::Unix => matches!(ch, '/' | '\0'),
        };

        if is_forbidden {
            s.push('_');
            modified = true;
        } else {
            s.push(ch);
        }
    }

    // 2. WindowsOrFat specific rules: trailing dots and spaces, reserved DOS names.
    if profile == TargetOsProfile::WindowsOrFat {
        let trimmed = s.trim_end_matches([' ', '.']);
        if trimmed.len() != s.len() {
            modified = true;
            if trimmed.is_empty() {
                s = "_".to_string();
            } else {
                s = trimmed.to_string();
            }
        }

        // Mask DOS device names: CON, PRN, AUX, NUL, COM1..9, LPT1..9 (with or without extension).
        let (stem, ext) = split_first_dot(&s);
        if is_dos_device_name(stem) {
            modified = true;
            s = if ext.is_empty() {
                format!("{stem}_")
            } else {
                format!("{stem}_{ext}")
            };
        }
    }

    // 3. Length capping: 255 bytes (and 255 UTF-16 units on WindowsOrFat).
    let max_len = 255;
    let utf8_len = s.len();
    let utf16_len = if profile == TargetOsProfile::WindowsOrFat {
        s.encode_utf16().count()
    } else {
        0
    };

    if utf8_len > max_len || utf16_len > max_len {
        modified = true;
        s = truncate_component_with_hash(&s, profile, max_len);
    }

    (s, modified)
}

/// Truncates an over-length component preserving its extension and appending `-<6_hex_blake3>`.
fn truncate_component_with_hash(raw: &str, profile: TargetOsProfile, max_limit: usize) -> String {
    let hash = blake3::hash(raw.as_bytes());
    let hex_hash = &hash.to_hex()[..6];
    let suffix = format!("-{hex_hash}");

    let (stem, ext) = split_last_dot(raw);
    let ext_effective = if ext.len() > 64 { "" } else { ext };

    let mut truncated_stem = String::new();
    for ch in stem.chars() {
        let mut candidate = truncated_stem.clone();
        candidate.push(ch);

        let cand_str = format!("{candidate}{suffix}{ext_effective}");
        let cand_utf8_len = cand_str.len();
        let cand_utf16_len = if profile == TargetOsProfile::WindowsOrFat {
            cand_str.encode_utf16().count()
        } else {
            0
        };

        if cand_utf8_len > max_limit || cand_utf16_len > max_limit {
            break;
        }
        truncated_stem = candidate;
    }

    format!("{truncated_stem}{suffix}{ext_effective}")
}

/// Splits a filename by the first dot (for DOS device name matching).
fn split_first_dot(s: &str) -> (&str, &str) {
    match s.find('.') {
        Some(idx) => (&s[..idx], &s[idx..]),
        None => (s, ""),
    }
}

/// Splits a filename by the last dot (for extension preservation).
fn split_last_dot(s: &str) -> (&str, &str) {
    match s.rfind('.') {
        Some(idx) if idx > 0 => (&s[..idx], &s[idx..]),
        _ => (s, ""),
    }
}

/// Checks whether a name matches a reserved DOS / Win32 device name.
fn is_dos_device_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Escapes bidirectional control characters and non-printable characters for safe UI rendering.
fn escape_for_display(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\u{202A}' => out.push_str("[LRE]"),
            '\u{202B}' => out.push_str("[RLE]"),
            '\u{202C}' => out.push_str("[PDF]"),
            '\u{202D}' => out.push_str("[LRO]"),
            '\u{202E}' => out.push_str("[RLO]"),
            '\u{2066}' => out.push_str("[LRI]"),
            '\u{2067}' => out.push_str("[RLI]"),
            '\u{2068}' => out.push_str("[FSI]"),
            '\u{2069}' => out.push_str("[PDI]"),
            c if c < '\u{20}' || c == '\u{7f}' => {
                out.push_str(&format!("\\u{{{:04X}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// Resolves path collisions in destination directories per §7.7 Rule 6.
pub struct CollisionResolver {
    case_sensitive: bool,
    normalization_insensitive: bool,
    allocated_paths: HashSet<String>,
}

impl CollisionResolver {
    /// Creates a new collision resolver with filesystem capability configuration.
    #[must_use]
    pub fn new(case_sensitive: bool, normalization_insensitive: bool) -> Self {
        Self {
            case_sensitive,
            normalization_insensitive,
            allocated_paths: HashSet::new(),
        }
    }

    /// Computes the folded key for collision detection.
    #[must_use]
    pub fn fold_key(&self, path_str: &str) -> String {
        let nfc: String = path_str.nfc().collect();
        if !self.case_sensitive {
            nfc.to_lowercase()
        } else if self.normalization_insensitive {
            nfc
        } else {
            path_str.to_string()
        }
    }

    /// Resolves an allocated relative path against the configured collision policy and existing allocations.
    ///
    /// # Errors
    /// Returns `StorageError::CollisionSkip` if policy is `Skip` and a collision is detected.
    pub fn resolve_path(
        &mut self,
        safe_path: &SafeRelativePath,
        policy: CollisionPolicy,
    ) -> Result<SafeRelativePath, StorageError> {
        self.resolve_path_with_disk(safe_path, policy, |_| false)
    }

    /// Resolves an allocated relative path against collisions in memory and on disk.
    ///
    /// # Errors
    /// Returns `StorageError::CollisionSkip` if policy is `Skip` and a collision is detected.
    pub fn resolve_path_with_disk<F>(
        &mut self,
        safe_path: &SafeRelativePath,
        policy: CollisionPolicy,
        disk_check: F,
    ) -> Result<SafeRelativePath, StorageError>
    where
        F: Fn(&Path) -> bool,
    {
        let initial_key = self.fold_key(safe_path.as_str());
        let collides =
            self.allocated_paths.contains(&initial_key) || disk_check(safe_path.as_path());

        if !collides {
            self.allocated_paths.insert(initial_key);
            return Ok(safe_path.clone());
        }

        match policy {
            CollisionPolicy::Overwrite => {
                self.allocated_paths.insert(initial_key);
                Ok(safe_path.clone())
            }
            CollisionPolicy::Skip => {
                Err(StorageError::CollisionSkip(safe_path.as_str().to_string()))
            }
            CollisionPolicy::AutoRename => {
                let mut components = safe_path.components().to_vec();
                let last = components.pop().unwrap_or_else(|| "file".to_string());
                let (stem, ext) = split_last_dot(&last);

                let mut counter = 1u32;
                loop {
                    let suffix = format!(" ({counter}){ext}");
                    let mut clamped_stem = stem.to_string();
                    while !clamped_stem.is_empty()
                        && (clamped_stem.len() + suffix.len() > 255
                            || clamped_stem.encode_utf16().count() + suffix.encode_utf16().count()
                                > 255)
                    {
                        clamped_stem.pop();
                    }
                    let candidate_name = format!("{clamped_stem}{suffix}");
                    let mut candidate_comps = components.clone();
                    candidate_comps.push(candidate_name);

                    let candidate_str = candidate_comps.join("/");
                    let candidate_key = self.fold_key(&candidate_str);
                    let mut candidate_path = PathBuf::new();
                    for comp in &candidate_comps {
                        candidate_path.push(comp);
                    }

                    if !self.allocated_paths.contains(&candidate_key)
                        && !disk_check(&candidate_path)
                    {
                        self.allocated_paths.insert(candidate_key);
                        return Ok(SafeRelativePath::from_components_internal(
                            safe_path.original_wire_path().to_string(),
                            candidate_comps,
                            true,
                        ));
                    }
                    counter = counter.saturating_add(1);
                }
            }
        }
    }
}

/// Prepends the `\\?\` prefix for Windows extended-length paths (§7.7 Rule 7).
///
/// Converts forward slashes to backslashes and applies `\\?\` or `\\?\UNC\` formatting.
/// On non-Windows platforms, returns the input path unchanged.
#[must_use]
pub fn to_extended_win32_path(abs_path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let s = abs_path.to_string_lossy();
        PathBuf::from(format_extended_win32_str(&s))
    }
    #[cfg(not(windows))]
    {
        abs_path.to_path_buf()
    }
}

/// Helper to format Windows extended-length path strings (usable on all platforms for testing).
#[must_use]
pub fn format_extended_win32_str(path_str: &str) -> String {
    if path_str.starts_with(r"\\?\") {
        return path_str.to_string();
    }
    let normalized = path_str.replace('/', "\\");
    if let Some(stripped) = normalized.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{stripped}")
    } else {
        format!(r"\\?\{normalized}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_macos_forbidden_characters() {
        let p = SafeRelativePath::from_wire_path("photos/2026:01:01.jpg", TargetOsProfile::MacOs)
            .unwrap();
        assert_eq!(p.as_str(), "photos/2026_01_01.jpg");
        assert!(p.was_renamed());
    }

    #[test]
    fn test_windows_reserved_com_and_lpt() {
        for i in 1..=9 {
            let com_bare = format!("com{i}");
            let p1 =
                SafeRelativePath::from_wire_path(&com_bare, TargetOsProfile::WindowsOrFat).unwrap();
            assert_eq!(p1.as_str(), format!("com{i}_"));

            let lpt_ext = format!("LPT{i}.LOG");
            let p2 =
                SafeRelativePath::from_wire_path(&lpt_ext, TargetOsProfile::WindowsOrFat).unwrap();
            assert_eq!(p2.as_str(), format!("LPT{i}_.LOG"));
        }
    }

    #[test]
    fn test_truncation_preserves_extension_and_hash() {
        let long_raw = format!("{}.zip", "x".repeat(260));
        let (sanitized, renamed) = sanitize_component(&long_raw, TargetOsProfile::WindowsOrFat);
        assert!(renamed);
        assert!(sanitized.len() <= 255);
        assert!(sanitized.ends_with(".zip"));
        assert!(sanitized.contains('-'));
    }

    #[test]
    fn test_display_escaped_all_bidi_controls() {
        let controls = [
            ('\u{202A}', "[LRE]"),
            ('\u{202B}', "[RLE]"),
            ('\u{202C}', "[PDF]"),
            ('\u{202D}', "[LRO]"),
            ('\u{202E}', "[RLO]"),
            ('\u{2066}', "[LRI]"),
            ('\u{2067}', "[RLI]"),
            ('\u{2068}', "[FSI]"),
            ('\u{2069}', "[PDI]"),
        ];

        for (ch, expected) in controls {
            let s = format!("safe{ch}name.txt");
            let p = SafeRelativePath::from_wire_path(&s, TargetOsProfile::Unix).unwrap();
            assert!(p.display_escaped().contains(expected));
            assert_eq!(p.as_str(), "safe_name.txt");
        }
    }
}
