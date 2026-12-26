//! AgentStepCheck — Test every step your AI agent takes.
//!
//! Evaluate recorded traces locally, without invoking tools or a model.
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
mod compare;
mod error;
mod evaluator;
mod event;
mod flow;
mod junit;
mod report;
mod rule;
mod trace;

pub use compare::{Change, ComparisonReport, RegressionPolicy, ToolStats};
pub use error::Error;
pub use event::{Approval, Decision, Event, ToolCall};
pub use flow::{Comparison, Flow};
pub use junit::JUnitSuite;
pub use report::{Code, Outcome, Redaction, Report, Status, Summary};
pub use rule::Rule;
pub use trace::{Trace, Usage, VERSION};
