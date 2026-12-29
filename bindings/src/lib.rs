//! In-process bindings for the AgentStepCheck evaluator.
//! Both runtimes use the same JSON boundary and redacted diagnostics.
use agentstepcheck::{Limits, RegressionPolicy, Report, Trace, catalog, policy};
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

fn options(text: &str) -> Result<Limits, Exception> {
    serde_json::from_str(text).map_err(|_| invalid("invalid input limits"))
}

fn trace(input: &str, limits: Limits) -> Result<Trace, Exception> {
    Trace::from_json_with(input, limits).map_err(|e| invalid(e.diagnostic()))
}
fn document(input: &str, limits: Limits) -> Result<Value, Exception> {
    policy::parse_yaml_with(input, limits).map_err(invalid)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn validate_rules(input: &str, settings: &str) -> Result<String, Exception> {
    let doc = document(input, options(settings)?)?;
    let count = policy::validate_rules(&doc).map_err(invalid)?.len();
    encode(&serde_json::json!({"version":"1.0","valid":true,"rules":count}))
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn validate_config(input: &str, settings: &str) -> Result<String, Exception> {
    policy::validate_config(&document(input, options(settings)?)?).map_err(invalid)?;
    encode(&serde_json::json!({"version":"1.0","valid":true}))
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn capabilities() -> Result<String, Exception> {
    encode(&catalog::capabilities().map_err(invalid)?)
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn list_rules() -> Result<String, Exception> {
    encode(&catalog::rules().map_err(invalid)?)
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn schema(name: &str) -> Result<String, Exception> {
    catalog::schema(name)
        .map(str::to_owned)
        .ok_or_else(|| invalid("unknown schema"))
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
pub fn validate(input: &str, settings: &str) -> Result<String, Exception> {
    let run = trace(input, options(settings)?)?;
    encode(&serde_json::json!({
        "version": run.version(),
        "agent": run.agent(),
        "events": run.events().len(),
        "calls": run.calls().count(),
    }))
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn evaluate(
    input: &str,
    policy: &str,
    junit: bool,
    settings: &str,
) -> Result<String, Exception> {
    let limits = options(settings)?;
    let run = trace(input, limits)?;
    let doc = document(policy, limits)?;
    let specs = policy::validate_rules(&doc).map_err(invalid)?;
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
    settings: &str,
    policy: Option<String>,
) -> Result<String, Exception> {
    let limits = options(settings)?;
    let config = match policy {
        Some(text) => policy::validate_config(&document(&text, limits)?).map_err(invalid)?,
        None => RegressionPolicy::default(),
    };
    let report = trace(baseline, limits)?
        .compare(&trace(candidate, limits)?, &config)
        .map_err(invalid)?;
    if junit {
        return Ok(report.to_junit_xml());
    }
    encode(&report)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[cfg_attr(not(target_arch = "wasm32"), pyfunction)]
pub fn from_otlp(
    input: &str,
    settings: &str,
    trace_id: Option<String>,
) -> Result<String, Exception> {
    let run = Trace::from_otlp_json_with(input, trace_id.as_deref(), options(settings)?).map_err(
        |error| match error {
            agentstepcheck::OtlpError::Trace(inner) => invalid(inner.diagnostic()),
            other => invalid(other),
        },
    )?;
    encode(&run)
}

#[cfg(not(target_arch = "wasm32"))]
#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(validate, module)?)?;
    module.add_function(wrap_pyfunction!(validate_rules, module)?)?;
    module.add_function(wrap_pyfunction!(validate_config, module)?)?;
    module.add_function(wrap_pyfunction!(capabilities, module)?)?;
    module.add_function(wrap_pyfunction!(list_rules, module)?)?;
    module.add_function(wrap_pyfunction!(schema, module)?)?;
    module.add_function(wrap_pyfunction!(evaluate, module)?)?;
    module.add_function(wrap_pyfunction!(compare, module)?)?;
    module.add_function(wrap_pyfunction!(from_otlp, module)?)?;
    Ok(())
}
