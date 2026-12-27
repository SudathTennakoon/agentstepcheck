//! In-process bindings for the AgentStepCheck evaluator.
//! Both runtimes use the same JSON boundary and redacted diagnostics.
use agentstepcheck::{Error, RegressionPolicy, Report, Trace, policy};
use serde::Serialize;
use serde_json::Value;

#[cfg(not(target_arch = "wasm32"))]
use pyo3::{PyErr as Exception, exceptions::PyValueError, prelude::*};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsError as Exception, prelude::*};

fn invalid(message: impl std::fmt::Display) -> Exception {
    #[cfg(target_arch = "wasm32")]
    return Exception::new(&message.to_string());
    #[cfg(not(target_arch = "wasm32"))]
    PyValueError::new_err(message.to_string())
}

fn decode_error(kind: &str, err: serde_json::Error) -> Exception {
    // Serde diagnostics can contain the supplied value or a complete JSON key.
    invalid(format!(
        "invalid {kind} JSON at line {}, column {}",
        err.line(),
        err.column()
    ))
}

fn trace(input: &str) -> Result<Trace, Exception> {
    Trace::from_json(input).map_err(|error| match error {
        Error::Json(err) => decode_error("trace", err),
        Error::DuplicateId(_) => invalid("duplicate event ID"),
        Error::UnsupportedVersion(_) => invalid("expected trace version 1.0"),
        other => invalid(other),
    })
}

fn document(input: &str) -> Result<Value, Exception> {
    policy::parse_yaml(input).map_err(invalid)
}

fn encode(value: &impl Serialize) -> Result<String, Exception> {
    serde_json::to_string(value).map_err(|_| invalid("could not encode result"))
}

#[derive(Serialize)]
struct Checked {
    passed: bool,
    #[serde(flatten)]
    report: Report,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn validate(input: &str) -> Result<String, Exception> {
    let run = trace(input)?;
    encode(&serde_json::json!({
        "version": run.version(),
        "agent": run.agent(),
        "events": run.events().len(),
        "calls": run.calls().count(),
    }))
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn evaluate(input: &str, policy: &str, junit: bool) -> Result<String, Exception> {
    let run = trace(input)?;
    let doc = document(policy)?;
    let specs = policy::rules(&doc).map_err(invalid)?;
    let rules: Vec<_> = specs.iter().map(policy::RuleSpec::rule).collect();
    let report = run.evaluate(&rules).map_err(invalid)?;
    if junit {
        return Ok(report.to_junit_xml());
    }
    encode(&Checked {
        passed: report.passed(),
        report,
    })
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn compare(
    baseline: &str,
    candidate: &str,
    junit: bool,
    policy: Option<String>,
) -> Result<String, Exception> {
    let config = match policy {
        Some(text) => policy::regression(&document(&text)?).map_err(invalid)?,
        None => RegressionPolicy::default(),
    };
    let report = trace(baseline)?
        .compare(&trace(candidate)?, &config)
        .map_err(invalid)?;
    if junit {
        return Ok(report.to_junit_xml());
    }
    encode(&report)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn from_otlp(input: &str, trace_id: Option<String>) -> Result<String, Exception> {
    let run = match trace_id {
        Some(id) => Trace::from_otlp_json_for(input, &id),
        None => Trace::from_otlp_json(input),
    }
    .map_err(invalid)?;
    encode(&run)
}

#[cfg(not(target_arch = "wasm32"))]
#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(validate, module)?)?;
    module.add_function(wrap_pyfunction!(evaluate, module)?)?;
    module.add_function(wrap_pyfunction!(compare, module)?)?;
    module.add_function(wrap_pyfunction!(from_otlp, module)?)?;
    Ok(())
}
