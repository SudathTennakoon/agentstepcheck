use thiserror::Error;

/// Input and configuration errors. Behavioural violations are reported separately.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// An argument or result could contain an integer rounded during decoding.
    #[error(
        "number outside the exact integer range for its representation, use a string for large identifiers"
    )]
    IntegerOutOfRange,
    /// A JSON object repeated a key in strict mode.
    #[error("duplicate JSON object key")]
    DuplicateKey,
    /// An explicitly configured per-document bound was exceeded.
    #[error("input limit exceeded: {0}")]
    LimitExceeded(&'static str),
    /// Reading the trace failed.
    #[error("could not read trace: {0}")]
    Io(#[from] std::io::Error),
    /// Malformed JSON or a field with the wrong type.
    #[error("invalid trace JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// Only trace schema 1.0 is supported.
    #[error("unsupported trace version {0:?}, expected 1.0")]
    UnsupportedVersion(String),
    /// Event IDs must be unique across all event types.
    #[error("duplicate event ID {0:?}")]
    DuplicateId(String),
    /// A required identifier is blank or arguments are not an object.
    #[error("invalid {field} at event {index}")]
    InvalidEvent {
        /// Zero-based index in the full event stream.
        index: usize,
        /// Name of the offending field.
        field: &'static str,
    },
    /// A rule was configured incorrectly.
    #[error("invalid {rule} rule: {reason}")]
    InvalidRule {
        /// Stable rule name.
        rule: &'static str,
        /// Explanation of the configuration error.
        reason: &'static str,
    },
    /// An empty rule set cannot establish a passing report.
    #[error("provide at least one rule")]
    EmptyRules,
    /// At least one threshold or behavioural check must be enabled.
    #[error("enable at least one regression check")]
    EmptyPolicy,
    /// Selective redaction requires valid JSON Pointers.
    #[error("provide a non-empty list of valid JSON Pointers for redaction")]
    InvalidRedaction,
}

impl Error {
    /// Diagnostic for untrusted recording inputs, without echoed version strings,
    /// identifiers, JSON keys or payload values. File names are left to callers.
    pub fn diagnostic(&self) -> String {
        match self {
            Self::Json(e) => format!(
                "invalid trace JSON or schema at line {}, column {}",
                e.line(),
                e.column()
            ),
            Self::DuplicateId(_) => "duplicate event ID".into(),
            Self::UnsupportedVersion(_) => "unsupported trace version, expected 1.0".into(),
            other => other.to_string(),
        }
    }
}
