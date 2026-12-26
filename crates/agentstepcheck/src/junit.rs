use std::{borrow::Cow, fmt::Write};

use crate::{ComparisonReport, Outcome, Report, Status};

/// A named group of checks or a single input error for a JUnit document.
pub struct JUnitSuite<'a> {
    name: Cow<'a, str>,
    results: Result<&'a [Outcome], &'a str>,
}

// Escape attribute and text content, including whitespace subject to attribute
// normalization. XML 1.0 cannot represent the remaining C0 controls.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            _ => out.push(c),
        }
    }
    out
}

impl<'a> JUnitSuite<'a> {
    /// Label a report, for example with its input path.
    pub fn new(name: impl Into<Cow<'a, str>>, outcomes: &'a [Outcome]) -> Self {
        Self {
            name: name.into(),
            results: Ok(outcomes),
        }
    }

    /// Represent an invalid input as one errored test.
    pub fn error(name: impl Into<Cow<'a, str>>, message: &'a str) -> Self {
        Self {
            name: name.into(),
            results: Err(message),
        }
    }

    /// Render one document. Violations and insufficient evidence both fail CI.
    pub fn to_xml(suites: &[Self]) -> String {
        let mut body = String::new();
        let (mut tests, mut failures, mut errors) = (0, 0, 0);
        for suite in suites {
            let name = escape(&suite.name);
            let (n, failed, invalid) = match suite.results {
                Ok(items) => (
                    items.len(),
                    items.iter().filter(|o| o.status != Status::Passed).count(),
                    0,
                ),
                Err(_) => (1, 0, 1),
            };
            tests += n;
            failures += failed;
            errors += invalid;
            let _ = writeln!(
                body,
                r#"  <testsuite name="{name}" tests="{n}" failures="{failed}" errors="{invalid}">"#
            );
            match suite.results {
                Ok(items) => {
                    for (index, item) in items.iter().enumerate() {
                        let _ = write!(
                            body,
                            r#"    <testcase classname="{name}" name="{} {}">"#,
                            index + 1,
                            escape(item.rule)
                        );
                        if item.status != Status::Passed {
                            let _ = write!(
                                body,
                                r#"<failure type="{:?}" message="{}">{}</failure>"#,
                                item.code,
                                escape(&item.message),
                                escape(&item.to_string())
                            );
                        }
                        body.push_str("</testcase>\n");
                    }
                }
                Err(message) => {
                    let _ = writeln!(
                        body,
                        r#"    <testcase classname="{name}" name="input"><error type="InvalidTrace" message="{}"/></testcase>"#,
                        escape(message)
                    );
                }
            }
            body.push_str("  </testsuite>\n");
        }
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuites tests="{tests}" failures="{failures}" errors="{errors}">
{body}</testsuites>"#
        )
    }
}

impl Report {
    /// Render this rule evaluation as JUnit XML.
    pub fn to_junit_xml(&self) -> String {
        JUnitSuite::to_xml(&[JUnitSuite::new("agentstepcheck.check", &self.outcomes)])
    }
}

impl ComparisonReport {
    /// Render this regression evaluation as JUnit XML.
    pub fn to_junit_xml(&self) -> String {
        JUnitSuite::to_xml(&[JUnitSuite::new("agentstepcheck.compare", &self.outcomes)])
    }
}
