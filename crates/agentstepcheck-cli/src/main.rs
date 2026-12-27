//! AgentStepCheck command-line interface for recorded JSON traces.
#![forbid(unsafe_code)]

mod config;

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use agentstepcheck::{JUnitSuite, Redaction, Report, Rule, Summary, Trace};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;
use thiserror::Error;

#[derive(Parser)]
#[command(
    name = "agentstepcheck",
    version,
    about = "AgentStepCheck — Test every step your AI agent takes.",
    after_help = "Exit codes: 0 passed, 1 violation or insufficient evidence, 2 invalid input or execution error."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Convert one Rig effect record array to a new schema 1.0 trace file.
    #[cfg(feature = "rig")]
    ImportRig {
        /// Local JSON array saved from a completed Rig RecordBuffer.
        input: PathBuf,
        /// New file for the full recording, including sensitive arguments and results.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Convert recorded OpenTelemetry GenAI tool spans to a new schema 1.0 trace file.
    ImportOtlp {
        /// Local OTLP/JSON span export.
        input: PathBuf,
        /// New file for the full recording, including sensitive arguments and results.
        #[arg(short, long)]
        output: PathBuf,
        /// Select a 32-digit hexadecimal trace ID from a multi-trace export.
        #[arg(long)]
        trace_id: Option<String>,
    },
    /// Evaluate a JSON trace or a directory of JSON traces.
    Check {
        /// Trace file or directory (top-level .json files only).
        input: PathBuf,
        /// Versioned YAML rule file.
        #[arg(long, short, default_value = "rules.yaml")]
        rules: PathBuf,
        /// Output format for people or automation.
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
        /// Include sensitive argument values in diagnostics. Use only with trusted output.
        #[arg(long)]
        show_arguments: bool,
        /// Hide this argument JSON Pointer when showing arguments. Repeat for more fields.
        #[arg(long = "redact", requires = "show_arguments", value_name = "POINTER")]
        redact: Vec<String>,
    },
    /// Compare a baseline and candidate JSON trace. By default reject new tools and increased failures.
    Compare {
        baseline: PathBuf,
        candidate: PathBuf,
        /// Versioned YAML regression policy.
        #[arg(short, long)]
        config: Option<PathBuf>,
        /// Output format for people or automation.
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Validate the schema and event IDs of one JSON trace.
    Validate {
        input: PathBuf,
        #[arg(long, value_enum, default_value_t = ValidationFormat::Text)]
        format: ValidationFormat,
    },
    /// Create a starter rules.yaml without overwriting existing files.
    Init,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
    Junit,
}

#[derive(Clone, Copy, ValueEnum)]
enum ValidationFormat {
    Text,
    Json,
}

#[derive(Debug, Error)]
enum Error {
    #[error("{path}: {source}")]
    File { path: PathBuf, source: io::Error },
    #[error("{path}: {source}")]
    Config {
        path: PathBuf,
        source: config::ConfigError,
    },
    #[error("{path}: {message}")]
    Trace { path: PathBuf, message: String },
    #[error("{0}: no JSON trace files found")]
    Empty(PathBuf),
    #[error("{0}: expected a regular file or directory")]
    Input(PathBuf),
    #[error("{0}")]
    Evaluation(#[from] agentstepcheck::Error),
    #[error("could not write output: {0}")]
    Output(#[from] io::Error),
    #[error("could not write JSON: {0}")]
    Json(#[from] serde_json::Error),
}

fn file_error(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    |source| Error::File {
        path: path.to_owned(),
        source,
    }
}

fn read_trace(path: &Path) -> Result<Trace, Error> {
    Trace::from_file(path).map_err(|error| {
        // Serde type errors can echo user data. Report the position without the raw input.
        let message = match error {
            agentstepcheck::Error::Json(e) => format!(
                "invalid trace JSON or schema at line {}, column {}",
                e.line(),
                e.column()
            ),
            other => other.to_string(),
        };
        Error::Trace {
            path: path.to_owned(),
            message,
        }
    })
}

fn trace_files(folder: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).map_err(file_error(folder))? {
        let entry = entry.map_err(file_error(folder))?;
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            && entry.file_type().map_err(file_error(&path))?.is_file()
        {
            files.push(path);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(Error::Empty(folder.to_owned()));
    }
    Ok(files)
}

#[derive(Serialize)]
struct Checked {
    path: PathBuf,
    passed: bool,
    #[serde(flatten)]
    report: Report,
}

#[derive(Serialize)]
struct Invalid {
    path: PathBuf,
    error: String,
}

#[derive(Serialize, Default)]
struct Batch {
    reports: Vec<Checked>,
    errors: Vec<Invalid>,
    summary: Summary,
}

fn json(out: &mut impl Write, value: &impl Serialize) -> Result<(), Error> {
    serde_json::to_writer(&mut *out, value)?;
    writeln!(out)?;
    Ok(())
}

fn check_file(
    path: &Path,
    rules: &[Rule<'_>],
    visibility: Redaction<'_>,
) -> Result<Checked, Error> {
    let trace = read_trace(path)?;
    let report = trace.evaluate_with(rules, visibility)?;
    Ok(Checked {
        path: path.to_owned(),
        passed: report.passed(),
        report,
    })
}

fn check(
    input: &Path,
    rules_path: &Path,
    format: Format,
    visibility: Redaction<'_>,
    out: &mut impl Write,
) -> Result<ExitCode, Error> {
    let source = fs::read_to_string(rules_path).map_err(file_error(rules_path))?;
    let invalid = |source| Error::Config {
        path: rules_path.to_owned(),
        source,
    };
    let document = config::parse(&source).map_err(invalid)?;
    let specs = agentstepcheck::policy::rules(&document).map_err(invalid)?;
    let rules: Vec<_> = specs.iter().map(|spec| spec.rule()).collect();
    let metadata = fs::metadata(input).map_err(file_error(input))?;
    if metadata.is_file() {
        let result = check_file(input, &rules, visibility)?;
        match format {
            Format::Text => writeln!(out, "{}", result.report)?,
            Format::Json => json(out, &result)?,
            Format::Junit => writeln!(out, "{}", result.report.to_junit_xml())?,
        }
        return Ok(if result.passed {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    if !metadata.is_dir() {
        return Err(Error::Input(input.to_owned()));
    }

    let mut batch = Batch::default();
    for path in trace_files(input)? {
        match check_file(&path, &rules, visibility) {
            Ok(checked) => {
                batch.summary.passed += checked.report.summary.passed;
                batch.summary.failed += checked.report.summary.failed;
                batch.summary.insufficient_evidence += checked.report.summary.insufficient_evidence;
                batch.reports.push(checked);
            }
            Err(Error::Trace { message, .. }) => batch.errors.push(Invalid {
                path,
                error: message,
            }),
            Err(other) => return Err(other),
        }
    }
    match format {
        Format::Json => json(out, &batch)?,
        Format::Junit => {
            let suites: Vec<_> = batch
                .reports
                .iter()
                .map(|r| JUnitSuite::new(r.path.to_string_lossy(), &r.report.outcomes))
                .chain(
                    batch
                        .errors
                        .iter()
                        .map(|e| JUnitSuite::error(e.path.to_string_lossy(), &e.error)),
                )
                .collect();
            writeln!(out, "{}", JUnitSuite::to_xml(&suites))?;
        }
        Format::Text => {
            for checked in &batch.reports {
                writeln!(
                    out,
                    "File: {}\n{}\n",
                    checked.path.display(),
                    checked.report
                )?;
            }
            for error in &batch.errors {
                writeln!(out, "ERROR {}: {}", error.path.display(), error.error)?;
            }
            writeln!(
                out,
                "Checked files: {}  Invalid files: {}  Passed: {}  Failed: {}  Insufficient evidence: {}",
                batch.reports.len(),
                batch.errors.len(),
                batch.summary.passed,
                batch.summary.failed,
                batch.summary.insufficient_evidence
            )?;
        }
    }
    Ok(if !batch.errors.is_empty() {
        ExitCode::from(2)
    } else if batch.summary.failed > 0 || batch.summary.insufficient_evidence > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn import<E: std::fmt::Display>(
    input: &Path,
    output: &Path,
    out: &mut impl Write,
    convert: impl FnOnce(&str) -> Result<Trace, E>,
) -> Result<(), Error> {
    let source = fs::read_to_string(input).map_err(file_error(input))?;
    let trace = convert(&source).map_err(|error| Error::Trace {
        path: input.to_owned(),
        message: error.to_string(),
    })?;
    // Validate and serialize before opening the destination. Never
    // overwrite a recording or print the converted payload to stdout.
    let data = trace.to_json()?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(output)
        .and_then(|mut file| file.write_all(data.as_bytes()))
        .map_err(file_error(output))?;
    let count = trace.calls().count();
    let suffix = if count == 1 { "" } else { "s" };
    writeln!(
        out,
        "Imported {count} tool call{suffix} into {}",
        output.display()
    )?;
    Ok(())
}

fn run(command: Command, out: &mut impl Write) -> Result<ExitCode, Error> {
    match command {
        #[cfg(feature = "rig")]
        Command::ImportRig { input, output } => import(&input, &output, out, Trace::from_rig_json)?,
        Command::ImportOtlp {
            input,
            output,
            trace_id,
        } => import(&input, &output, out, |source| match trace_id {
            Some(id) => Trace::from_otlp_json_for(source, &id),
            None => Trace::from_otlp_json(source),
        })?,
        Command::Check {
            input,
            rules,
            format,
            show_arguments,
            redact,
        } => {
            let pointers: Vec<_> = redact.iter().map(String::as_str).collect();
            let visibility = if !pointers.is_empty() {
                Redaction::HideFields(&pointers)
            } else if show_arguments {
                Redaction::ShowArguments
            } else {
                Redaction::HideArguments
            };
            return check(&input, &rules, format, visibility, out);
        }
        Command::Compare {
            baseline,
            candidate,
            config,
            format,
        } => {
            let policy = if let Some(path) = config {
                let source = fs::read_to_string(&path).map_err(file_error(&path))?;
                config::regression(&source).map_err(|source| Error::Config { path, source })?
            } else {
                Default::default()
            };
            let report = read_trace(&baseline)?.compare(&read_trace(&candidate)?, &policy)?;
            match format {
                Format::Text => writeln!(out, "{report}")?,
                Format::Json => json(out, &report)?,
                Format::Junit => writeln!(out, "{}", report.to_junit_xml())?,
            }
            if !report.passed() {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Validate { input, format } => {
            let trace = read_trace(&input)?;
            match format {
                ValidationFormat::Text => writeln!(
                    out,
                    "Valid trace {} (schema {}, {} events)",
                    input.display(),
                    trace.version(),
                    trace.events().len()
                )?,
                ValidationFormat::Json => json(
                    out,
                    &serde_json::json!({"valid":true,"path":input,"version":trace.version(),"events":trace.events().len()}),
                )?,
            }
        }
        Command::Init => {
            let path = Path::new("rules.yaml");
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(file_error(path))?;
            file.write_all(include_bytes!("../rules.yaml"))
                .map_err(file_error(path))?;
            writeln!(
                out,
                "Created rules.yaml. Edit the rules, then run agentstepcheck check trace.json"
            )?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let args = Cli::parse();
    match run(args.command, &mut io::stdout().lock()) {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "error: {error}");
            ExitCode::from(2)
        }
    }
}
