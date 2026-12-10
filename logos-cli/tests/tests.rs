//! The `logos-cli` binary generates, formats, checks and writes lexers as its options ask.

/// Runs of the built binary, observed through their exit status, streams and output files.
#[cfg(test)]
mod tests {
  use std::ffi::OsStr;
  use std::ffi::OsString;
  use std::fs;
  use std::io;
  use std::iter;
  use std::path::Path;

  use strict_standard::EnvironmentChange;
  use strict_standard::InputPolicy;
  use strict_standard::ProcessOutput;
  use strict_standard::ProcessRequest;
  use strict_test_support::PredicateFailure;
  use strict_test_support::TempDir;
  use strict_test_support::TestFailure;
  use strict_test_support::capture;
  use strict_test_support::ensure_snapshot;
  use strict_test_support::ensure_that;

  /// The binary under test, as Cargo built it for this test run.
  const BINARY: &str = env!("CARGO_BIN_EXE_logos-cli");

  /// Fixture holding a valid lexer definition.
  const INPUT_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/input.rs");

  /// Name of the code generator this build uses, as it appears in snapshot names.
  const CODEGEN: &str = if cfg!(feature = "state_machine_codegen") {
    "state_machine"
  } else {
    "tailcall"
  };

  /// A lexer definition whose two tokens match the same input.
  const CONFLICTING_LEXER: &str = "#[derive(Logos)]\nenum Token {\n    #[token(\"a\")]\n    First,\n    #[token(\"a\")]\n    Second,\n}\n";

  /// One run of the binary and the output file it was pointed at.
  #[derive(Debug)]
  struct Run {
    /// Exit status and both captured streams.
    output: ProcessOutput,
    /// Contents of the output file after the run, or `None` when no file exists there.
    file:   Option<String>,
  }

  /// A scenario that could not be set up, or an observation that differs from its contract.
  #[derive(Debug, thiserror::Error)]
  enum CliTestError<Subject> {
    /// A temporary directory, a fixture file, a process or a snapshot failed.
    #[error(transparent)]
    Fixture(#[from] TestFailure),
    /// The whole observation, with the contract it does not meet.
    #[error(transparent)]
    Observation(Box<PredicateFailure<Subject>>),
  }

  /// Outcome of a scenario that observes a `Subject`.
  type Checked<Subject> = Result<(), CliTestError<Subject>>;

  /// Raw output, the binary's formatted output, and `rustfmt`'s own formatting of the raw output.
  type FormatOutputs = (ProcessOutput, ProcessOutput, ProcessOutput);

  /// Hold `observed` to a scenario's contract, keeping the whole observation on either outcome.
  fn observe<Subject>(
    observed: Subject,
    context: &'static str,
    accepts: impl FnOnce(&Subject) -> bool,
  ) -> Result<Subject, CliTestError<Subject>> {
    ensure_that(observed, context, accepts).map_err(|failure| CliTestError::Observation(Box::new(failure)))
  }

  /// Write a fixture file.
  fn write(path: &Path, contents: &str) -> Result<(), TestFailure> {
    fs::write(path, contents).map_err(|source| TestFailure::Io {
      context: "write a fixture file",
      source,
    })
  }

  /// Run the binary with `arguments`, capturing both of its output streams.
  fn cli<Argument: AsRef<OsStr>>(arguments: &[Argument]) -> Result<ProcessOutput, TestFailure> {
    capture(&ProcessRequest::new(
      BINARY,
      arguments.iter().map(|argument| argument.as_ref().to_os_string()),
    ))
  }

  /// A request that runs the binary on `input` with `--output <path>` and `flags`.
  fn to_file(input: &Path, flags: &[&str], path: &Path) -> ProcessRequest {
    let mut request = ProcessRequest::new(BINARY, [input.as_os_str(), OsStr::new("--output"), path.as_os_str()]);
    request.arguments.extend(flags.iter().map(OsString::from));
    request
  }

  /// Run `request` and read back the output file at `path`.
  fn observe_run(request: &ProcessRequest, path: &Path) -> Result<Run, TestFailure> {
    let output = capture(request)?;
    let file = match fs::read_to_string(path) {
      Ok(text) => Some(text),
      Err(error) if error.kind() == io::ErrorKind::NotFound => None,
      Err(source) => {
        return Err(TestFailure::Io {
          context: "read the output file back",
          source,
        });
      }
    };
    Ok(Run {
      output,
      file,
    })
  }

  /// Run the binary on `input` with `--output <path>` and `flags`, and read the output file back.
  fn run_to_file(input: &Path, flags: &[&str], path: &Path) -> Result<Run, TestFailure> {
    observe_run(&to_file(input, flags, path), path)
  }

  /// Whether a run exited with status 1, printed nothing and reported `message` on standard error.
  fn fails_with(output: &ProcessOutput, message: &str) -> bool {
    output.status.code() == Some(1) && output.stdout.is_empty() && String::from_utf8_lossy(&output.stderr).contains(message)
  }

  #[test]
  fn generated_code_is_written_to_a_new_file() -> Checked<Run> {
    let directory = TempDir::new("logos-cli-new-file")?;
    let created = run_to_file(Path::new(INPUT_FILE), &[], &directory.child("output.gen.rs"))?;
    let written = observe(created, "generating into a missing file creates it and prints no code", |run| {
      run.output.status.success() && run.output.stdout.is_empty() && run.file.is_some()
    })?;

    let snapshot = Path::new(env!("CARGO_MANIFEST_DIR"))
      .join("tests/snapshots")
      .join(format!("tests__{CODEGEN}-nofmt.snap"));
    ensure_snapshot(
      written.file.as_deref().unwrap_or_default(),
      &snapshot,
      "the written code matches its snapshot",
    )?;
    Ok(())
  }

  /// Generate into a new file with `flags`, then check that file with the same flags.
  fn written_then_checked(label: &str, flags: &[&str]) -> Checked<[Run; 2]> {
    let directory = TempDir::new(label)?;
    let path = directory.child("output.gen.rs");
    let written = run_to_file(Path::new(INPUT_FILE), flags, &path)?;
    let checked = run_to_file(Path::new(INPUT_FILE), &[flags, &["--check"]].concat(), &path)?;
    observe(
      [written, checked],
      "the check accepts the file the same options wrote and leaves it as it was",
      |runs| {
        let [ref first, ref second] = *runs;
        first.output.status.success()
          && second.output.status.success()
          && second.output.stdout.is_empty()
          && first.file.is_some()
          && first.file == second.file
      },
    )
    .map(drop)
  }

  #[test]
  fn check_accepts_the_file_it_would_write() -> Checked<[Run; 2]> {
    written_then_checked("logos-cli-check", &[])
  }

  #[test]
  fn check_accepts_the_formatted_file_it_would_write() -> Checked<[Run; 2]> {
    written_then_checked("logos-cli-check-format", &["--format"])
  }

  #[test]
  fn check_does_not_compare_line_endings() -> Checked<(Run, String)> {
    let directory = TempDir::new("logos-cli-line-endings")?;
    let path = directory.child("output.gen.rs");
    let written = run_to_file(Path::new(INPUT_FILE), &["--format"], &path)?;
    let with_carriage_returns = written.file.unwrap_or_default().replace('\n', "\r\n");
    write(&path, &with_carriage_returns)?;

    let checked = run_to_file(Path::new(INPUT_FILE), &["--format", "--check"], &path)?;
    observe(
      (checked, with_carriage_returns),
      "a file that differs from the generated code only in its line endings passes the check and keeps them",
      |observed| {
        observed.1.matches("\r\n").count() > 1
          && observed.0.output.status.success()
          && observed.0.file.as_deref() == Some(observed.1.as_str())
      },
    )
    .map(drop)
  }

  #[test]
  fn check_rejects_a_stale_file_and_leaves_it_alone() -> Checked<Run> {
    let directory = TempDir::new("logos-cli-stale-check")?;
    let path = directory.child("output.gen.rs");
    write(&path, "some random data")?;

    let checked = run_to_file(Path::new(INPUT_FILE), &["--check"], &path)?;
    let report = format!("error: contents of {} differed from generated code", path.display());
    observe(
      checked,
      "a stale file fails the check, is named in the report and keeps its contents",
      |run| fails_with(&run.output, &report) && run.file.as_deref() == Some("some random data"),
    )
    .map(drop)
  }

  #[test]
  fn a_stale_file_is_replaced_with_the_generated_code() -> Checked<[Run; 2]> {
    let directory = TempDir::new("logos-cli-stale-write")?;
    let stale_path = directory.child("stale.gen.rs");
    write(&stale_path, "some random data")?;

    let replaced = run_to_file(Path::new(INPUT_FILE), &[], &stale_path)?;
    let created = run_to_file(Path::new(INPUT_FILE), &[], &directory.child("new.gen.rs"))?;
    observe(
      [replaced, created],
      "a stale file ends up with the code that a new file receives",
      |runs| {
        let [ref stale, ref fresh] = *runs;
        stale.output.status.success() && fresh.output.status.success() && fresh.file.is_some() && stale.file == fresh.file
      },
    )
    .map(drop)
  }

  #[test]
  fn check_without_an_output_path_is_a_usage_error() -> Checked<ProcessOutput> {
    let rejected = cli(&[INPUT_FILE, "--check"])?;
    observe(
      rejected,
      "`--check` alone is rejected as a usage error that names the missing option",
      |output| output.status.code() == Some(2) && output.stdout.is_empty() && String::from_utf8_lossy(&output.stderr).contains("--output"),
    )
    .map(drop)
  }

  #[test]
  fn format_prints_what_rustfmt_makes_of_the_generated_code() -> Checked<FormatOutputs> {
    let generated = cli(&[INPUT_FILE])?;
    let formatted = cli(&[INPUT_FILE, "--format"])?;
    let mut rustfmt = ProcessRequest::new("rustfmt", iter::empty::<&str>());
    rustfmt.stdin = InputPolicy::Bytes(generated.stdout.clone());
    let reference = capture(&rustfmt)?;

    observe(
      (generated, formatted, reference),
      "logos-cli formats its generated source with the active rustfmt",
      |outputs| {
        // The CLI adds a terminating newline when writing the formatter output to stdout.
        let formatted_source = outputs.1.stdout.strip_suffix(b"\n");
        outputs.0.status.success()
          && outputs.1.status.success()
          && outputs.2.status.success()
          && formatted_source == Some(outputs.2.stdout.as_slice())
          && outputs.1.stdout != outputs.0.stdout
      },
    )
    .map(drop)
  }

  #[test]
  fn format_reports_a_rustfmt_that_cannot_be_started() -> Checked<Run> {
    let directory = TempDir::new("logos-cli-no-rustfmt")?;
    let path = directory.child("output.gen.rs");
    let mut request = to_file(Path::new(INPUT_FILE), &["--format"], &path);
    // The binary looks for `rustfmt` in this empty directory only.
    request.environment.push(EnvironmentChange::Set {
      name:  "PATH".into(),
      value: directory.path().into(),
    });

    let failed = observe_run(&request, &path)?;
    observe(failed, "a missing rustfmt is reported and nothing is written", |run| {
      fails_with(&run.output, "error: failed to run rustfmt") && run.file.is_none()
    })
    .map(drop)
  }

  #[test]
  fn format_reports_a_rustfmt_that_fails() -> Checked<Run> {
    let directory = TempDir::new("logos-cli-failing-rustfmt")?;
    // `rustfmt` reads its configuration from the working directory and rejects this one.
    write(&directory.child("rustfmt.toml"), "max_width = \"wide\"\n")?;
    let path = directory.child("output.gen.rs");
    let mut request = to_file(Path::new(INPUT_FILE), &["--format"], &path);
    request.current_dir = Some(directory.path().to_path_buf());

    let failed = observe_run(&request, &path)?;
    observe(failed, "a failing rustfmt is reported and nothing is written", |run| {
      let report = String::from_utf8_lossy(&run.output.stderr);
      // `rustfmt` can exit before it has read the code, which is reported as a failure to run it.
      let names_rustfmt = report.contains("error: rustfmt did not succeed") || report.contains("error: failed to run rustfmt");
      run.output.status.code() == Some(1) && run.output.stdout.is_empty() && names_rustfmt && run.file.is_none()
    })
    .map(drop)
  }

  #[test]
  fn an_invalid_lexer_is_reported_and_nothing_is_written() -> Checked<(Run, Run, ProcessOutput)> {
    let directory = TempDir::new("logos-cli-invalid-lexer")?;
    let input = directory.child("input.rs");
    write(&input, CONFLICTING_LEXER)?;
    let existing = directory.child("existing.gen.rs");
    write(&existing, "kept")?;

    let onto_existing = run_to_file(&input, &[], &existing)?;
    let onto_missing = run_to_file(&input, &[], &directory.child("missing.gen.rs"))?;
    let onto_stdout = cli(&[&input])?;
    observe(
      (onto_existing, onto_missing, onto_stdout),
      "an invalid lexer exits with status 1, reports every error, prints no code and leaves both paths as they were",
      |observed| {
        [&observed.0.output, &observed.1.output, &observed.2].iter().all(|output| {
          fails_with(output, "error: failed to generate a lexer:")
            && fails_with(
              output,
              "The pattern #[token(\"a\")] ::First can match simultaneously with the following variants:",
            )
            && fails_with(
              output,
              "The pattern #[token(\"a\")] ::Second can match simultaneously with the following variants:",
            )
        }) && observed.0.file.as_deref() == Some("kept")
          && observed.1.file.is_none()
      },
    )
    .map(drop)
  }

  /// Run the binary on a file holding `input`, which it must reject with `message`.
  fn rejected_input(label: &str, input: &str, message: &str) -> Checked<ProcessOutput> {
    let directory = TempDir::new(label)?;
    let path = directory.child("input.rs");
    write(&path, input)?;
    let rejected = cli(&[&path])?;
    observe(
      rejected,
      "input that holds no lexer definition exits with status 1 and says why",
      |output| fails_with(output, message),
    )
    .map(drop)
  }

  #[test]
  fn input_that_is_not_rust_tokens_is_reported() -> Checked<ProcessOutput> {
    rejected_input("logos-cli-not-tokens", "enum Token {", "error: failed to parse input as Rust code:")
  }

  #[test]
  fn input_that_is_not_an_enum_is_reported() -> Checked<ProcessOutput> {
    rejected_input("logos-cli-not-an-enum", "struct Token;", "error: failed to generate a lexer:")
  }

  #[test]
  fn a_missing_input_file_is_reported_with_its_path() -> Checked<ProcessOutput> {
    let directory = TempDir::new("logos-cli-missing-input")?;
    let path = directory.child("absent.rs");
    let rejected = cli(&[&path])?;
    let named = path.display().to_string();
    observe(rejected, "a missing input exits with status 1 and names the path", |output| {
      fails_with(output, &named)
    })
    .map(drop)
  }
}
