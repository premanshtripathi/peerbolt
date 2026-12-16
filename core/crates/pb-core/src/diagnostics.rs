// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Redacted logging wrapper, rolling local log file, and in-memory ring buffer for diagnostics export.
//!
//! Defined in `docs/PLAN_V2.md` (§9.5) and Phase 6 (`#37`–`#39`).
//! Ensures sensitive privacy fields (usernames, file paths, IP addresses, display names) are
//! sanitized by default, while capping `peerbolt.log` (+ rotated `.1`) strictly to 5 MB.

use std::collections::VecDeque;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize, Serializer};

static UNREDACTED_MODE: AtomicBool = AtomicBool::new(false);

/// Returns `true` when compiled with `--features disable-telemetry` (#39).
pub const fn is_telemetry_compiled_out() -> bool {
    cfg!(feature = "disable-telemetry")
}

/// Enables or disables unredacted logging across the engine.
pub fn set_unredacted_logging(enabled: bool) {
    UNREDACTED_MODE.store(enabled, Ordering::Relaxed);
}

/// Returns whether unredacted logging is currently enabled.
pub fn is_unredacted_logging() -> bool {
    UNREDACTED_MODE.load(Ordering::Relaxed)
}

/// Maximum size in bytes for the active `peerbolt.log` file before rotating to `.1`.
/// Combined with one rotated backup (`peerbolt.log.1`), total disk footprint stays <= 5 MB.
pub const ROLLING_LOG_MAX_FILE_BYTES: u64 = 2_500_000;

/// Total disk budget across `peerbolt.log` and `peerbolt.log.1` (~5 MB).
pub const ROLLING_LOG_TOTAL_CAP_BYTES: u64 = ROLLING_LOG_MAX_FILE_BYTES * 2;

/// Sanitizes free-form diagnostic text by stripping local usernames/paths and IPv4 addresses
/// unless `is_unredacted_logging()` is explicitly enabled.
pub fn sanitize_diagnostic_text(input: &str) -> String {
    if is_unredacted_logging() {
        return input.to_string();
    }
    let paths_scrubbed = scrub_user_paths(input);
    scrub_ipv4_literals(&paths_scrubbed)
}

fn scrub_user_paths(input: &str) -> String {
    let mut out = input.to_string();
    for prefix in [
        "/home/",
        "/Users/",
        "C:\\Users\\",
        "c:\\users\\",
        "C:/Users/",
        "c:/users/",
    ] {
        out = redact_segment_after_prefix(&out, prefix);
    }
    out
}

fn redact_segment_after_prefix(input: &str, prefix: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(prefix) {
        result.push_str(&rest[..idx]);
        result.push_str(prefix);
        let after = &rest[idx + prefix.len()..];
        let mut end = after.len();
        for (i, ch) in after.char_indices() {
            if ch == '/'
                || ch == '\\'
                || ch.is_whitespace()
                || ch == '"'
                || ch == '\''
                || ch == ')'
                || ch == ']'
                || ch == ','
            {
                end = i;
                break;
            }
        }
        if end > 0 {
            result.push_str("<redacted>");
        }
        rest = &after[end..];
    }
    result.push_str(rest);
    result
}

fn scrub_ipv4_literals(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let prev_ok = i == 0
            || !(bytes[i - 1].is_ascii_alphanumeric()
                || bytes[i - 1] == b'.'
                || bytes[i - 1] == b'_');
        if prev_ok && bytes[i].is_ascii_digit() {
            if let Some((end_idx, is_ipv4)) = try_match_ipv4(bytes, i) {
                if is_ipv4 {
                    out.push_str("<ip>");
                    i = end_idx;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn try_match_ipv4(bytes: &[u8], start: usize) -> Option<(usize, bool)> {
    let mut pos = start;
    for octet_idx in 0..4 {
        let digit_start = pos;
        let mut val: u32 = 0;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            val = val * 10 + (bytes[pos] - b'0') as u32;
            pos += 1;
            if pos - digit_start > 3 {
                return None;
            }
        }
        if pos == digit_start || val > 255 {
            return None;
        }
        if octet_idx < 3 {
            if pos >= bytes.len() || bytes[pos] != b'.' {
                return None;
            }
            pos += 1;
        }
    }
    let next_ok = pos == bytes.len()
        || !(bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'.' || bytes[pos] == b'_');
    Some((pos, next_ok))
}

/// A wrapper around potentially privacy-sensitive data.
///
/// Formats as `"<redacted>"` in `Display`, `Debug`, and `Serialize` unless
/// unredacted logging is explicitly toggled via `set_unredacted_logging(true)`.
#[derive(Clone, PartialEq, Eq)]
pub struct Redacted<T>(pub T);

impl<T> Redacted<T> {
    /// Wraps a value in a `Redacted` container.
    pub fn new(val: T) -> Self {
        Self(val)
    }

    /// Unwraps the protected value.
    pub fn into_inner(self) -> T {
        self.0
    }

    /// Borrows the protected value.
    pub fn inner(&self) -> &T {
        &self.0
    }
}

impl<T: fmt::Display> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if is_unredacted_logging() {
            write!(f, "{}", self.0)
        } else {
            write!(f, "<redacted>")
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if is_unredacted_logging() {
            write!(f, "{:?}", self.0)
        } else {
            write!(f, "<redacted>")
        }
    }
}

impl<T: Serialize> Serialize for Redacted<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        if is_unredacted_logging() {
            self.0.serialize(serializer)
        } else {
            serializer.serialize_str("<redacted>")
        }
    }
}

/// Diagnostic severity level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DiagnosticLevel {
    /// Debug diagnostic details.
    Debug,
    /// Informational operational message.
    Info,
    /// Warning condition.
    Warn,
    /// Error event.
    Error,
}

impl fmt::Display for DiagnosticLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Debug => write!(f, "DEBUG"),
            Self::Info => write!(f, "INFO"),
            Self::Warn => write!(f, "WARN"),
            Self::Error => write!(f, "ERROR"),
        }
    }
}

/// A structured entry recorded in the diagnostics buffer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiagnosticEntry {
    /// Milliseconds since Unix epoch.
    pub timestamp_millis: u64,
    /// Severity level.
    pub level: DiagnosticLevel,
    /// Optional session handle associated with this entry.
    pub session: Option<u32>,
    /// High-level diagnostic message.
    pub message: String,
    /// Optional sanitized or redacted detail string.
    pub detail: Option<String>,
}

/// Maximum capacity of the in-memory diagnostics ring buffer (5,000 entries per §9.5).
pub const DIAGNOSTICS_CAPACITY: usize = 5000;

struct RollingLogSink {
    path: PathBuf,
    backup_path: PathBuf,
    max_bytes_per_file: u64,
    current_bytes: u64,
}

impl RollingLogSink {
    fn new(path: PathBuf, max_bytes_per_file: u64) -> Self {
        let mut backup_os = path.as_os_str().to_os_string();
        backup_os.push(".1");
        let backup_path = PathBuf::from(backup_os);
        let current_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Self {
            path,
            backup_path,
            max_bytes_per_file: max_bytes_per_file.max(1024),
            current_bytes,
        }
    }

    fn append_line(&mut self, line: &str) {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let line_len = line.len() as u64;
        if self.current_bytes > 0
            && self.current_bytes.saturating_add(line_len) > self.max_bytes_per_file
        {
            let _ = fs::remove_file(&self.backup_path);
            if fs::rename(&self.path, &self.backup_path).is_err() {
                let _ = fs::copy(&self.path, &self.backup_path);
                let _ = File::create(&self.path);
            }
            self.current_bytes = 0;
        }
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = file.set_permissions(fs::Permissions::from_mode(0o600));
            }
            if file.write_all(line.as_bytes()).is_ok() {
                self.current_bytes = self.current_bytes.saturating_add(line_len);
            }
        }
    }

    fn total_bytes(&self) -> u64 {
        let cur = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let bak = fs::metadata(&self.backup_path)
            .map(|m| m.len())
            .unwrap_or(0);
        cur.saturating_add(bak)
    }
}

fn format_entry_line(entry: &DiagnosticEntry) -> String {
    let session_str = match entry.session {
        Some(s) => format!("[Session {}] ", s),
        None => String::new(),
    };
    let detail_str = match entry.detail {
        Some(ref d) => format!(" -- {}", d),
        None => String::new(),
    };
    format!(
        "{} [{}] {}{}{}\n",
        entry.timestamp_millis, entry.level, session_str, entry.message, detail_str
    )
}

/// Thread-safe in-memory ring buffer holding the last 5,000 structured diagnostic entries (§9.5),
/// optionally mirrored to a size-capped rolling log file (`peerbolt.log`, #37).
pub struct DiagnosticsBuffer {
    entries: Mutex<VecDeque<DiagnosticEntry>>,
    file_sink: Mutex<Option<RollingLogSink>>,
}

impl Default for DiagnosticsBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl DiagnosticsBuffer {
    /// Creates a new empty `DiagnosticsBuffer`.
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(VecDeque::with_capacity(DIAGNOSTICS_CAPACITY)),
            file_sink: Mutex::new(None),
        }
    }

    /// Attaches a size-capped rolling log file (`path` + `<path>.1`) and flushes any
    /// already-recorded startup entries into it (#37).
    pub fn attach_log_file(&self, path: PathBuf, max_bytes_per_file: u64) {
        let mut sink = RollingLogSink::new(path, max_bytes_per_file);
        let existing: Vec<DiagnosticEntry> = self.entries.lock().unwrap().iter().cloned().collect();
        for entry in &existing {
            sink.append_line(&format_entry_line(entry));
        }
        *self.file_sink.lock().unwrap() = Some(sink);
    }

    /// Returns the attached rolling log file path, if configured.
    pub fn log_file_path(&self) -> Option<PathBuf> {
        self.file_sink
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| s.path.clone())
    }

    /// Returns the combined disk usage in bytes across active and rotated log files.
    pub fn log_total_bytes(&self) -> u64 {
        self.file_sink
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| s.total_bytes())
            .unwrap_or(0)
    }

    /// Records a structured diagnostic entry into the buffer (and rolling log if attached),
    /// sanitizing usernames/paths/IPv4 literals unless unredacted logging is enabled.
    pub fn record(
        &self,
        level: DiagnosticLevel,
        session: Option<u32>,
        message: impl Into<String>,
        detail: Option<String>,
    ) {
        let timestamp_millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let sanitized_message = sanitize_diagnostic_text(&message.into());
        let sanitized_detail = detail.map(|d| sanitize_diagnostic_text(&d));

        let entry = DiagnosticEntry {
            timestamp_millis,
            level,
            session,
            message: sanitized_message,
            detail: sanitized_detail,
        };

        let line = format_entry_line(&entry);
        {
            let mut entries = self.entries.lock().unwrap();
            if entries.len() >= DIAGNOSTICS_CAPACITY {
                entries.pop_front();
            }
            entries.push_back(entry);
        }
        if let Some(ref mut sink) = *self.file_sink.lock().unwrap() {
            sink.append_line(&line);
        }
    }

    /// Returns a snapshot of all currently stored diagnostic entries.
    pub fn entries(&self) -> Vec<DiagnosticEntry> {
        let entries = self.entries.lock().unwrap();
        entries.iter().cloned().collect()
    }

    /// Returns the count of recorded entries.
    pub fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    /// Returns `true` if the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.lock().unwrap().is_empty()
    }

    /// Clears all entries from the in-memory buffer.
    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }

    /// Exports the recorded diagnostics as a pretty-printed JSON string.
    pub fn export_json(&self) -> Result<String, serde_json::Error> {
        let snapshot = self.entries();
        serde_json::to_string_pretty(&snapshot)
    }

    /// Exports the recorded diagnostics as plain text.
    pub fn export_text(&self) -> String {
        let snapshot = self.entries();
        let mut out = String::new();
        for entry in snapshot {
            out.push_str(&format_entry_line(&entry));
        }
        out
    }

    /// Convenience helper returning whether a file exists at `path`.
    pub fn file_exists(path: &Path) -> bool {
        path.exists()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redacted_wrapper() {
        set_unredacted_logging(false);
        let secret_path = Redacted::new("/home/user/secret.pdf".to_string());
        assert_eq!(format!("{}", secret_path), "<redacted>");
        assert_eq!(format!("{:?}", secret_path), "<redacted>");

        set_unredacted_logging(true);
        assert_eq!(format!("{}", secret_path), "/home/user/secret.pdf");
        set_unredacted_logging(false);
    }

    #[test]
    fn test_sanitize_diagnostic_text_strips_usernames_and_ipv4() {
        set_unredacted_logging(false);
        let raw = "Failed reading /home/alice/docs/a.pdf and C:\\Users\\bob\\Desktop\\x.txt from 192.168.1.42:41330 on v0.0.1-dev";
        let clean = sanitize_diagnostic_text(raw);
        assert!(!clean.contains("alice"));
        assert!(!clean.contains("bob"));
        assert!(!clean.contains("192.168.1.42"));
        assert!(clean.contains("/home/<redacted>/docs/a.pdf"));
        assert!(clean.contains("C:\\Users\\<redacted>\\Desktop\\x.txt"));
        assert!(clean.contains("<ip>:41330"));
        assert!(clean.contains("v0.0.1-dev"));

        set_unredacted_logging(true);
        assert_eq!(sanitize_diagnostic_text(raw), raw);
        set_unredacted_logging(false);
    }

    #[test]
    fn test_rolling_log_file_rotates_and_respects_cap() {
        set_unredacted_logging(false);
        let tmp = tempfile::tempdir().unwrap();
        let log_path = tmp.path().join("peerbolt.log");
        let buf = DiagnosticsBuffer::new();
        buf.record(DiagnosticLevel::Info, None, "startup event", None);
        buf.attach_log_file(log_path.clone(), 1500);

        for i in 0..40 {
            buf.record(
                DiagnosticLevel::Warn,
                Some(i),
                format!("Transfer failed for /Users/tester/file_{i}.bin at 10.0.0.5:41330"),
                Some("wire=0x09".to_string()),
            );
        }

        let backup_path = tmp.path().join("peerbolt.log.1");
        assert!(log_path.exists());
        assert!(backup_path.exists());
        assert!(buf.log_total_bytes() <= 3500);

        let active_text = fs::read_to_string(&log_path).unwrap();
        assert!(!active_text.contains("tester"));
        assert!(!active_text.contains("10.0.0.5"));
        assert!(active_text.contains("wire=0x09"));
    }

    #[test]
    fn test_diagnostics_buffer_ring_eviction() {
        let buf = DiagnosticsBuffer::new();
        for i in 0..(DIAGNOSTICS_CAPACITY + 10) {
            buf.record(DiagnosticLevel::Info, Some(1), format!("msg {}", i), None);
        }

        assert_eq!(buf.len(), DIAGNOSTICS_CAPACITY);
        let entries = buf.entries();
        assert_eq!(entries.first().unwrap().message, "msg 10");
        assert_eq!(
            entries.last().unwrap().message,
            format!("msg {}", DIAGNOSTICS_CAPACITY + 9)
        );

        let json = buf.export_json().unwrap();
        assert!(json.contains("msg 10"));

        let text = buf.export_text();
        assert!(text.contains("[Session 1] msg 10"));
    }
}
