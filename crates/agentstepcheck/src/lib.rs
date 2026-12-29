//! AgentStepCheck — Test every step your AI agent takes.
//!
//! Evaluate recorded traces locally, without invoking tools or a model.
//! Combine built-in rules and application-specific [`CustomRule`] implementations
//! in a [`RuleSet`]. Enable the `otlp` feature to import OpenTelemetry JSON.
//! Enable `rig` to import recorded Rig dispatches from a buffer, slice or JSON.
//! The [`policy`] module decodes versioned rule and regression documents.
//! Enable `yaml` to read the same policy files as the CLI.
//!
//! Use [`catalog::capabilities`] to discover the numeric bounds. Record
//! identifiers as strings at the source. Argument and result integer tokens
//! must fit i64 or u64. Float magnitudes must be below 2^53. Strict imports
//! check duplicate keys in JSON-encoded tool arguments as well as the export.
//!
//! ```
//! use agentstepcheck::{Rule, Trace};
//! let trace = Trace::from_json(r#"{
//!   "version":"1.0", "events":[
//!     {"type":"tool_call","id":"a","tool":"lookup","args":{"key":"abc"}}
//!   ]
//! }"#)?;
//! trace.assert_called("lookup");
//! trace.assert_argument("lookup", "/key", "abc");
//! let report = trace.evaluate(&[Rule::MaxCalls(1), Rule::NeverCalled("delete")])?;
//! assert!(report.passed());
//! # Ok::<(), agentstepcheck::Error>(())
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod actions;
mod assertions;
pub mod catalog;
mod compare;
mod custom;
mod error;
mod evaluator;
mod event;
mod flow;
mod junit;
mod limits;
mod numbers;
#[cfg(feature = "otlp")]
mod otlp;
pub mod policy;
mod report;
#[cfg(feature = "rig")]
mod rig;
mod rule;
mod trace;

pub use compare::{Change, ComparisonReport, RegressionPolicy, ToolStats};
pub use custom::{CustomOutcome, CustomRule, RuleSet};
pub use error::Error;
pub use event::{Approval, Decision, Event, ToolCall};
pub use flow::{Comparison, Flow};
pub use junit::JUnitSuite;
pub use limits::Limits;
#[cfg(feature = "otlp")]
pub use otlp::OtlpError;
pub use report::{Code, Outcome, Redaction, Report, Status, Summary};
#[cfg(feature = "rig")]
pub use rig::RigError;
pub use rule::Rule;
pub use trace::{Trace, Usage, VERSION};
