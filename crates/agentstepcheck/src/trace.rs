use std::{collections::HashSet, fs, path::Path};

use serde::{Deserialize, Serialize};

use crate::{Error, Event, ToolCall};

/// Supported JSON schema version, independent of the crate version.
pub const VERSION: &str = "1.0";

/// Optional totals for the whole run. Missing counters are unknown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    /// Tokens supplied to the model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    /// Tokens produced by the model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    /// Millionths of a currency unit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_micros: Option<u64>,
    /// Total elapsed milliseconds for the whole run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

impl Usage {
    /// Exact token count when both counters were recorded.
    pub fn total_tokens(&self) -> Option<u128> {
        Some(u128::from(self.input_tokens?) + u128::from(self.output_tokens?))
    }
}

/// Validated, ordered observations. Construction and deserialization validate the same invariants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawTrace")]
pub struct Trace {
    version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<String>,
    events: Vec<Event>,
    #[serde(skip_serializing_if = "Option::is_none")]
    usage: Option<Usage>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTrace {
    version: String,
    agent: Option<String>,
    events: Vec<Event>,
    usage: Option<Usage>,
}

impl TryFrom<RawTrace> for Trace {
    type Error = Error;

    fn try_from(raw: RawTrace) -> Result<Self, Error> {
        if raw.version != VERSION {
            return Err(Error::UnsupportedVersion(raw.version));
        }
        let mut ids = HashSet::with_capacity(raw.events.len());
        for (index, event) in raw.events.iter().enumerate() {
            event.validate(index)?;
            if !ids.insert(event.id()) {
                return Err(Error::DuplicateId(event.id().into()));
            }
        }
        Ok(Self {
            version: raw.version,
            agent: raw.agent,
            events: raw.events,
            usage: raw.usage,
        })
    }
}

impl Trace {
    /// Validate events and construct a trace with no optional metadata.
    ///
    /// ```
    /// use agentstepcheck::{Event, ToolCall, Trace};
    /// let call = ToolCall::new("one", "search", serde_json::json!({"query":"Rust"}));
    /// let trace = Trace::new(vec![Event::ToolCall(call)])?.with_agent("research");
    /// trace.assert_call_count("search", 1);
    /// # Ok::<(), agentstepcheck::Error>(())
    /// ```
    pub fn new(events: Vec<Event>) -> Result<Self, Error> {
        RawTrace {
            version: VERSION.into(),
            agent: None,
            events,
            usage: None,
        }
        .try_into()
    }

    /// Set the agent label.
    pub fn with_agent(mut self, name: impl Into<String>) -> Self {
        self.agent = Some(name.into());
        self
    }

    /// Set trace-wide resource counters.
    pub fn with_usage(mut self, usage: Usage) -> Self {
        self.usage = Some(usage);
        self
    }

    /// Read and validate a UTF-8 JSON file.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, Error> {
        Self::from_json(&fs::read_to_string(path)?)
    }

    /// Parse and validate a JSON string.
    pub fn from_json(json: &str) -> Result<Self, Error> {
        serde_json::from_str::<RawTrace>(json)?.try_into()
    }

    /// Serialize the complete trace, including sensitive data.
    pub fn to_json(&self) -> Result<String, Error> {
        Ok(serde_json::to_string(self)?)
    }

    /// Schema version.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Agent label, if supplied.
    pub fn agent(&self) -> Option<&str> {
        self.agent.as_deref()
    }

    /// All recorded events in their original order.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Trace-wide totals if recorded.
    pub fn usage(&self) -> Option<&Usage> {
        self.usage.as_ref()
    }

    /// Tool attempts in trace order, including failures and excluding approvals.
    /// Use [`Self::events`] for indices into the full event stream.
    pub fn calls(&self) -> impl Iterator<Item = &ToolCall> {
        self.events.iter().filter_map(|event| match event {
            Event::ToolCall(call) => Some(call),
            Event::Approval(_) => None,
        })
    }
}
