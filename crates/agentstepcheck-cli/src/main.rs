//! AgentStepCheck command-line interface for recorded JSON traces.
#![forbid(unsafe_code)]

mod config;

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use agentstepcheck::{JUnitSuite, Limits, Redaction, Report, Rule, Summary, Trace};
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
    /// How to write execution errors to stderr after parsing arguments.
    #[arg(long,global=true,value_enum,default_value_t=ValidationFormat::Text)]
    error_format: ValidationFormat,
    #[command(flatten)]
    input_options: InputOptions,
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Args, Default)]
struct InputOptions {
    /// Reject duplicate object keys in JSON input.
    #[arg(long, global = true)]
    strict: bool,
    /// Maximum UTF-8 bytes per input document.
    #[arg(long, global = true)]
    max_input_bytes: Option<usize>,
    /// Maximum events per native trace.
    #[arg(long, global = true)]
    max_events: Option<usize>,
    /// Maximum rules in a policy.
    #[arg(long, global = true)]
    max_rules: Option<usize>,
    /// Maximum nested containers per document.
    #[arg(long, global = true)]
    max_depth: Option<usize>,
}
impl From<InputOptions> for Limits {
    fn from(o: InputOptions) -> Self {
        Self {
            strict: o.strict,
            max_input_bytes: o.max_input_bytes,
            max_events: o.max_events,
            max_rules: o.max_rules,
            max_depth: o.max_depth,
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Discover supported formats, numeric bounds and engine version offline.
    Capabilities {
        #[arg(long, value_enum, default_value_t = ValidationFormat::Text)]
        format: ValidationFormat,
    },
    /// List built-in rules and their parameter schemas.
    Rules {
        #[arg(long, value_enum, default_value_t = ValidationFormat::Text)]
        format: ValidationFormat,
    },
    /// Describe a built-in rule, with an example and diagnostic codes.
    Explain {
        rule: String,
        #[arg(long, value_enum, default_value_t = ValidationFormat::Text)]
        format: ValidationFormat,
    },
    /// Print a bundled JSON Schema. See capabilities for the list.
    Schema { name: String },
    /// Validate a YAML rules policy without a recording.
    ValidateRules {
        input: PathBuf,
        #[arg(long, value_enum, default_value_t = ValidationFormat::Text)]
        format: ValidationFormat,
    },
    /// Validate a regression policy without a recording.
    ValidateConfig {
        input: PathBuf,
        #[arg(long, value_enum, default_value_t = ValidationFormat::Text)]
        format: ValidationFormat,
    },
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
        #[command(flatten)]
        report: ReportOptions,
        /// Visit nested directories without following directory symlinks.
        #[arg(long)]
        recursive: bool,
        /// Stop after the first invalid or unsuccessful file.
        #[arg(long)]
        fail_fast: bool,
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
        #[command(flatten)]
        report: ReportOptions,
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
    Jsonl,
}

#[derive(Clone, Copy, ValueEnum)]
enum ValidationFormat {
    Text,
    Json,
}

#[derive(Debug, Error)]
enum Error {
    #[error("--summary-only cannot be combined with JUnit")]
    Options,
    #[error("unknown rule, run agentstepcheck rules")]
    UnknownRule,
    #[error("unknown schema, see agentstepcheck schema --help")]
    UnknownSchema,
    #[error("{path}: {source}")]
    File { path: PathBuf, source: io::Error },
    #[error("{path}: {source}")]
    Config {
        path: PathBuf,
        source: config::ConfigError,
    },
    #[error("{path}: {message}")]
    Trace {
        path: PathBuf,
        message: String,
        reason: Option<&'static str>,
    },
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

impl Error {
    fn diagnostic(&self) -> serde_json::Value {
        let (category, code) = match self {
            Self::Options => ("configuration", "InvalidOptions"),
            Self::Config { .. } => ("configuration", "InvalidPolicy"),
            Self::UnknownRule => ("configuration", "UnknownRule"),
            Self::UnknownSchema => ("configuration", "UnknownSchema"),
            Self::Trace { .. } => ("input", "InvalidTrace"),
            Self::Empty(_) => ("input", "EmptyDirectory"),
            Self::Input(_) => ("input", "InvalidPath"),
            Self::File { .. } => ("io", "FileError"),
            Self::Evaluation(agentstepcheck::Error::LimitExceeded(_)) => ("input", "LimitExceeded"),
            Self::Evaluation(_) => ("configuration", "InvalidEvaluation"),
            Self::Output(_) | Self::Json(_) => ("io", "OutputError"),
        };
        let mut value = serde_json::json!({"error":{"category":category,"code":code,"message":self.to_string()}});
        if let Self::Trace {
            reason: Some(reason),
            ..
        } = self
        {
            value["error"]["reason"] = (*reason).into();
        }
        if let Self::Config {
            source: config::ConfigError::Rule { index, .. },
            ..
        } = self
        {
            value["error"]["rule_index"] = (*index).into();
        }
        value
    }
}

fn file_error(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    |source| Error::File {
        path: path.to_owned(),
        source,
    }
}

fn read_trace(path: &Path, limits: Limits) -> Result<Trace, Error> {
    Trace::from_file_with(path, limits).map_err(|error| {
        // Serde type errors can echo user data. Report the position without the raw input.
        let message = error.diagnostic();
        Error::Trace {
            path: path.to_owned(),
            reason: trace_reason(&error),
            message,
        }
    })
}

fn trace_files(folder: &Path, recursive: bool) -> Result<Vec<PathBuf>, Error> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_owned()];
    while let Some(dir) = pending.pop() {
        let folder = &dir;
        for entry in fs::read_dir(folder).map_err(file_error(folder))? {
            let entry = entry.map_err(file_error(folder))?;
            let path = entry.path();
            let kind = entry.file_type().map_err(file_error(&path))?;
            if recursive && kind.is_dir() {
                pending.push(path);
                continue;
            }
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                && kind.is_file()
            {
                files.push(path);
            }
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
    limits: Limits,
    path: &Path,
    rules: &[Rule<'_>],
    visibility: Redaction<'_>,
) -> Result<Checked, Error> {
    let trace = read_trace(path, limits)?;
    let report = trace.evaluate_with(rules, visibility)?;
    Ok(Checked {
        path: path.to_owned(),
        passed: report.passed(),
        report,
    })
}

#[derive(clap::Args)]
struct ReportOptions {
    /// Output format. JSON Lines emits one record per file and a final batch summary.
    #[arg(long, value_enum, default_value_t = Format::Text)]
    format: Format,
    /// Write to a new file without overwriting existing files.
    #[arg(long, short)]
    output: Option<PathBuf>,
    /// Return the exit status without normal report output.
    #[arg(long,short, conflicts_with_all=["output","summary_only"])]
    quiet: bool,
    /// Emit aggregate counts only (text or JSON).
    #[arg(long)]
    summary_only: bool,
}

impl ReportOptions {
    fn writer<'a>(&self, out: &'a mut impl Write) -> Result<Box<dyn Write + 'a>, Error> {
        if self.summary_only && matches!(self.format, Format::Junit) {
            return Err(Error::Options);
        }
        if let Some(path) = &self.output {
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            return Ok(Box::new(io::BufWriter::new(
                options.open(path).map_err(file_error(path))?,
            )));
        }
        if self.quiet {
            return Ok(Box::new(io::sink()));
        }
        Ok(Box::new(out))
    }
    fn summary(
        &self,
        out: &mut impl Write,
        counts: &Summary,
        checked: usize,
        invalid: usize,
    ) -> Result<(), Error> {
        if matches!(self.format, Format::Text) {
            writeln!(
                out,
                "Checked files: {checked}  Invalid files: {invalid}  Passed: {}  Failed: {}  Insufficient evidence: {}",
                counts.passed, counts.failed, counts.insufficient_evidence
            )?;
        } else {
            json(
                out,
                &serde_json::json!({"summary":counts,"checked":checked,"invalid":invalid}),
            )?;
        }
        Ok(())
    }
}

struct BatchOptions {
    report: ReportOptions,
    recursive: bool,
    fail_fast: bool,
}

fn check(
    limits: Limits,
    input: &Path,
    rules_path: &Path,
    options: BatchOptions,
    visibility: Redaction<'_>,
    out: &mut impl Write,
) -> Result<ExitCode, Error> {
    let report = &options.report;
    let format = report.format;
    let source = read_input(rules_path, limits)?;
    let invalid = |source| Error::Config {
        path: rules_path.to_owned(),
        source,
    };
    let document = agentstepcheck::policy::parse_yaml_with(&source, limits).map_err(invalid)?;
    let specs = agentstepcheck::policy::validate_rules(&document).map_err(invalid)?;
    let rules: Vec<_> = specs.iter().map(|spec| spec.rule()).collect();
    let metadata = fs::metadata(input).map_err(file_error(input))?;
    if metadata.is_file() {
        let result = check_file(limits, input, &rules, visibility)?;
        let out = &mut report.writer(out)?;
        if report.summary_only {
            report.summary(out, &result.report.summary, 1, 0)?;
        } else {
            match format {
                Format::Text => writeln!(out, "{}", result.report)?,
                Format::Json | Format::Jsonl => json(out, &result)?,
                Format::Junit => writeln!(out, "{}", result.report.to_junit_xml())?,
            }
        }
        out.flush()?;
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
    let paths = trace_files(input, options.recursive)?;
    let out = &mut report.writer(out)?;
    let (mut checked_count, mut invalid_count) = (0, 0);
    let stream = matches!(format, Format::Jsonl);
    let retain = !report.summary_only && !report.quiet;
    for path in paths {
        match check_file(limits, &path, &rules, visibility) {
            Ok(checked) => {
                batch.summary.passed += checked.report.summary.passed;
                batch.summary.failed += checked.report.summary.failed;
                batch.summary.insufficient_evidence += checked.report.summary.insufficient_evidence;
                checked_count += 1;
                if retain {
                    if stream {
                        json(out, &checked)?;
                    } else {
                        batch.reports.push(checked);
                    }
                }
            }
            Err(Error::Trace { message, .. }) => {
                invalid_count += 1;
                if retain {
                    let error = Invalid {
                        path,
                        error: message,
                    };
                    if stream {
                        json(out, &error)?;
                    } else {
                        batch.errors.push(error);
                    }
                }
            }
            Err(other) => return Err(other),
        }
        if stream {
            out.flush()?;
        }
        if options.fail_fast
            && (invalid_count > 0
                || batch.summary.failed > 0
                || batch.summary.insufficient_evidence > 0)
        {
            break;
        }
    }
    match format {
        _ if report.quiet => {}
        _ if report.summary_only => {
            report.summary(out, &batch.summary, checked_count, invalid_count)?
        }
        Format::Jsonl => report.summary(out, &batch.summary, checked_count, invalid_count)?,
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
    out.flush()?;
    Ok(if invalid_count > 0 {
        ExitCode::from(2)
    } else if batch.summary.failed > 0 || batch.summary.insufficient_evidence > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn read_input(path: &Path, limits: Limits) -> Result<String, Error> {
    limits.read(path).map_err(|e| match e {
        agentstepcheck::Error::Io(e) => file_error(path)(e),
        other => other.into(),
    })
}

fn trace_reason(error: &agentstepcheck::Error) -> Option<&'static str> {
    use agentstepcheck::Error;
    match error {
        Error::IntegerOutOfRange => Some("IntegerOutOfRange"),
        Error::DuplicateKey => Some("DuplicateKey"),
        Error::LimitExceeded(_) => Some("LimitExceeded"),
        _ => None,
    }
}

fn import_error(input: &Path, error: agentstepcheck::Error) -> Error {
    match error {
        agentstepcheck::Error::LimitExceeded(_) | agentstepcheck::Error::DuplicateKey => {
            error.into()
        }
        _ => Error::Trace {
            path: input.to_owned(),
            reason: trace_reason(&error),
            message: error.diagnostic(),
        },
    }
}

fn import(
    limits: Limits,
    input: &Path,
    output: &Path,
    out: &mut impl Write,
    convert: impl FnOnce(&str) -> Result<Trace, Error>,
) -> Result<(), Error> {
    let source = read_input(input, limits)?;
    let trace = convert(&source)?;
    // Validate and serialize before opening the destination.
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

fn run(limits: Limits, command: Command, out: &mut impl Write) -> Result<ExitCode, Error> {
    match command {
        Command::Schema { name } => write!(
            out,
            "{}",
            agentstepcheck::catalog::schema(&name).ok_or(Error::UnknownSchema)?
        )?,
        Command::Capabilities { format } => {
            let info = agentstepcheck::catalog::capabilities()?;
            match format {
                ValidationFormat::Json => json(out, &info)?,
                ValidationFormat::Text => {
                    writeln!(out, "{}", serde_json::to_string_pretty(&info)?)?
                }
            }
        }
        Command::Rules { format } => {
            let rules = agentstepcheck::catalog::rules()?;
            match format {
                ValidationFormat::Json => json(out, &rules)?,
                ValidationFormat::Text => {
                    for item in rules {
                        writeln!(out, "{}  {}", item.name, item.description)?;
                    }
                }
            }
        }
        Command::Explain { rule, format } => {
            let item = agentstepcheck::catalog::rules()?
                .into_iter()
                .find(|r| r.name == rule)
                .ok_or(Error::UnknownRule)?;
            match format {
                ValidationFormat::Json => json(out, &item)?,
                ValidationFormat::Text => writeln!(
                    out,
                    "{}\n{}\nRequired parameters: {}\nExample: {}\nDiagnostic codes: {}",
                    item.name,
                    item.description,
                    item.required.join(", "),
                    item.example,
                    item.diagnostic_codes.join(", ")
                )?,
            }
        }
        Command::ValidateRules { input, format } => {
            let source = read_input(&input, limits)?;
            let invalid = |source| Error::Config {
                path: input.clone(),
                source,
            };
            let doc = agentstepcheck::policy::parse_yaml_with(&source, limits).map_err(invalid)?;
            let count = agentstepcheck::policy::validate_rules(&doc)
                .map_err(invalid)?
                .len();
            match format {
                ValidationFormat::Text => {
                    writeln!(out, "Valid policy (schema 1.0, {count} rules)")?
                }
                ValidationFormat::Json => json(
                    out,
                    &serde_json::json!({"valid":true,"version":"1.0","rules":count}),
                )?,
            }
        }
        Command::ValidateConfig { input, format } => {
            let source = read_input(&input, limits)?;
            config::regression(&source, limits).map_err(|source| Error::Config {
                path: input,
                source,
            })?;
            match format {
                ValidationFormat::Text => writeln!(out, "Valid regression policy (schema 1.0)")?,
                ValidationFormat::Json => {
                    json(out, &serde_json::json!({"valid":true,"version":"1.0"}))?
                }
            }
        }
        #[cfg(feature = "rig")]
        Command::ImportRig { input, output } => import(limits, &input, &output, out, |source| {
            Trace::from_rig_json_with(source, limits).map_err(|e| match e {
                agentstepcheck::RigError::Trace(inner) => import_error(&input, inner),
                other => Error::Trace {
                    path: input.clone(),
                    reason: None,
                    message: other.to_string(),
                },
            })
        })?,
        Command::ImportOtlp {
            input,
            output,
            trace_id,
        } => import(limits, &input, &output, out, |source| {
            Trace::from_otlp_json_with(source, trace_id.as_deref(), limits).map_err(|e| match e {
                agentstepcheck::OtlpError::Trace(inner) => import_error(&input, inner),
                other => Error::Trace {
                    path: input.clone(),
                    reason: None,
                    message: other.to_string(),
                },
            })
        })?,
        Command::Check {
            input,
            rules,
            report,
            recursive,
            fail_fast,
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
            return check(
                limits,
                &input,
                &rules,
                BatchOptions {
                    report,
                    recursive,
                    fail_fast,
                },
                visibility,
                out,
            );
        }
        Command::Compare {
            baseline,
            candidate,
            config,
            report: options,
        } => {
            let policy = if let Some(path) = config {
                let source = read_input(&path, limits)?;
                config::regression(&source, limits)
                    .map_err(|source| Error::Config { path, source })?
            } else {
                Default::default()
            };
            let report = read_trace(&baseline, limits)?
                .compare(&read_trace(&candidate, limits)?, &policy)?;
            let out = &mut options.writer(out)?;
            if options.summary_only {
                options.summary(out, &report.summary, 1, 0)?;
            } else {
                match options.format {
                    Format::Text => writeln!(out, "{report}")?,
                    Format::Json | Format::Jsonl => json(out, &report)?,
                    Format::Junit => writeln!(out, "{}", report.to_junit_xml())?,
                }
            }
            out.flush()?;
            if !report.passed() {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Validate { input, format } => {
            let trace = read_trace(&input, limits)?;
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
    match run(
        args.input_options.into(),
        args.command,
        &mut io::stdout().lock(),
    ) {
        Ok(code) => code,
        Err(error) => {
            match args.error_format {
                ValidationFormat::Text => {
                    let _ = writeln!(io::stderr().lock(), "error: {error}");
                }
                ValidationFormat::Json => {
                    let _ = json(&mut io::stderr().lock(), &error.diagnostic());
                }
            }
            ExitCode::from(2)
        }
    }
}
