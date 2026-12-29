//! Optional guardrails for untrusted input. Existing entry points retain their defaults.
use crate::{Error, Trace};
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use std::{cell::Cell, collections::HashSet, fmt, fs::File, io::Read, path::Path};

/// Per-document limits. A missing limit leaves the decoder's own safeguards in place.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    /// Reject duplicate object keys even in nested arguments and results.
    pub strict: bool,
    /// Maximum UTF-8 bytes for each input, including whitespace.
    pub max_input_bytes: Option<usize>,
    /// Maximum entries in the trace's events array, including approvals.
    pub max_events: Option<usize>,
    /// Maximum rules in one policy.
    pub max_rules: Option<usize>,
    /// Maximum nested JSON containers, counting the root as one.
    pub max_depth: Option<usize>,
}

impl Limits {
    /// Read at most the configured byte count plus one byte to detect overflow.
    pub fn read(self, path: impl AsRef<Path>) -> Result<String, Error> {
        let Some(max) = self.max_input_bytes else {
            return Ok(std::fs::read_to_string(path)?);
        };
        let mut bytes = Vec::new();
        File::open(path)?
            .take((max as u64).saturating_add(1))
            .read_to_end(&mut bytes)?;
        self.check_size(bytes.len())?;
        String::from_utf8(bytes)
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidData).into())
    }

    fn check_size(self, size: usize) -> Result<(), Error> {
        if self.max_input_bytes.is_some_and(|max| size > max) {
            return Err(Error::LimitExceeded("input bytes"));
        }
        Ok(())
    }

    /// An import or encoded argument object isn't a native trace. A field named
    /// "events" there is user data. Count only the converted tool calls.
    #[cfg(any(feature = "otlp", feature = "rig"))]
    pub(crate) fn check_import(self, input: &str) -> Result<(), Error> {
        Self {
            max_events: None,
            ..self
        }
        .check_json(input)
    }

    #[cfg(any(feature = "otlp", feature = "rig"))]
    pub(crate) fn check_import_count(self, count: usize) -> Result<(), Error> {
        if self.max_events.is_some_and(|max| count > max) {
            return Err(Error::LimitExceeded("events"));
        }
        Ok(())
    }

    /// Check a JSON document before decoding. The optional scan never builds a second JSON tree.
    pub fn check_json(self, input: &str) -> Result<(), Error> {
        self.check_size(input.len())?;
        if self.strict || self.max_depth.is_some() || self.max_events.is_some() {
            let failure = Cell::new(None);
            let mut parser = serde_json::Deserializer::from_str(input);
            Scan {
                limits: self,
                depth: 0,
                events: false,
                failure: &failure,
            }
            .deserialize(&mut parser)
            .and_then(|_| parser.end())
            .map_err(|e| failure.take().unwrap_or(Error::Json(e)))?;
        }
        Ok(())
    }
}

impl Trace {
    /// Parse a trace with explicit input limits and optional duplicate-key detection.
    pub fn from_json_with(input: &str, limits: Limits) -> Result<Self, Error> {
        limits.check_json(input)?;
        Self::from_json(input)
    }
    /// Read and validate a trace with bounded file input.
    pub fn from_file_with(path: impl AsRef<Path>, limits: Limits) -> Result<Self, Error> {
        Self::from_json_with(&limits.read(path)?, limits)
    }
}

#[derive(Clone, Copy)]
struct Scan<'a> {
    limits: Limits,
    depth: usize,
    events: bool,
    failure: &'a Cell<Option<Error>>,
}

impl Scan<'_> {
    fn reject<E: de::Error>(self, error: Error) -> E {
        self.failure.set(Some(error));
        E::custom("input rejected")
    }
    fn child<E: de::Error>(self) -> Result<Self, E> {
        if self.limits.max_depth.is_some_and(|max| self.depth >= max) {
            return Err(self.reject(Error::LimitExceeded("depth")));
        }
        Ok(Self {
            depth: self.depth + 1,
            events: false,
            ..self
        })
    }
}

impl<'de> DeserializeSeed<'de> for Scan<'_> {
    type Value = ();
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Scan<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
        let mut child = self.child()?;
        let mut seen = HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            child.events = self.depth == 0 && key == "events";
            if self.limits.strict && !seen.insert(key) {
                return Err(self.reject(Error::DuplicateKey));
            }
            map.next_value_seed(child)?;
        }
        Ok(())
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<(), S::Error> {
        let child = self.child()?;
        let mut count = 0;
        while seq.next_element_seed(child)?.is_some() {
            count += 1usize;
            if self.events && self.limits.max_events.is_some_and(|max| count > max) {
                return Err(self.reject(Error::LimitExceeded("events")));
            }
        }
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
}
