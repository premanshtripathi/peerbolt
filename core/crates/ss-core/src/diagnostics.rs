//! Redacted logging wrapper and in-memory ring buffer for diagnostics export.
//!
//! Defined in `docs/PLAN_V2.md` (§9.5).
//! Ensures sensitive privacy fields (file paths, IP addresses, display names) are redacted
//! by default, while allowing structured diagnostic export for debugging.

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize, Serializer};

static UNREDACTED_MODE: AtomicBool = AtomicBool::new(false);

/// Enables or disables unredacted logging across the engine.
pub fn set_unredacted_logging(enabled: bool) {
    UNREDACTED_MODE.store(enabled, Ordering::Relaxed);
}

/// Returns whether unredacted logging is currently enabled.
pub fn is_unredacted_logging() -> bool {
    UNREDACTED_MODE.load(Ordering::Relaxed)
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

/// Thread-safe in-memory ring buffer holding the last 5,000 structured diagnostic entries (§9.5).
pub struct DiagnosticsBuffer {
    entries: Mutex<VecDeque<DiagnosticEntry>>,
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
        }
    }

    /// Records a structured diagnostic entry into the buffer, evicting the oldest if at capacity.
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

        let entry = DiagnosticEntry {
            timestamp_millis,
            level,
            session,
            message: message.into(),
            detail,
        };

        let mut entries = self.entries.lock().unwrap();
        if entries.len() >= DIAGNOSTICS_CAPACITY {
            entries.pop_front();
        }
        entries.push_back(entry);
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

    /// Clears all entries from the buffer.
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
            let session_str = match entry.session {
                Some(s) => format!("[Session {}] ", s),
                None => String::new(),
            };
            let detail_str = match entry.detail {
                Some(ref d) => format!(" -- {}", d),
                None => String::new(),
            };
            out.push_str(&format!(
                "{} [{}] {}{}{}\n",
                entry.timestamp_millis, entry.level, session_str, entry.message, detail_str
            ));
        }
        out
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
