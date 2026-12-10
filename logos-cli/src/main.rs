//! Command-line front end for the Logos code generator.
//!
//! The input file holds one enum that derives `Logos`. The output is that enum without its Logos
//! attributes, followed by the generated `Logos` implementation.

use std::io;
use std::io::Write as _;
use std::iter;
use std::path::PathBuf;
use std::process::ExitCode;
use std::process::ExitStatus;
use std::string::FromUtf8Error;

use clap::Parser;
use fs_err as fs;
use logos_codegen::GenerateError;
use proc_macro2::LexError;
use proc_macro2::TokenStream;
use strict_standard::InputPolicy;
use strict_standard::OutputPolicy;
use strict_standard::ProcessError;
use strict_standard::ProcessExecutor as _;
use strict_standard::ProcessRequest;
use strict_standard::SystemEffects;

/// Logos as a CLI!
#[derive(Parser)]
#[command(author, version, about, long_about = None)]
struct Args {
  /// Input file to process
  input:  PathBuf,
  /// Path to write output. By default output is printed to stdout.
  #[arg(long, short)]
  output: Option<PathBuf>,
  /// Checks whether the output file is up-to-date instead of writing to it. Requires --output to be
  /// specified.
  #[arg(long, requires = "output")]
  check:  bool,
  /// Invokes `rustfmt` on the generated code. `rustfmt` must be in $PATH.
  #[arg(long)]
  format: bool,
}

impl Args {
  /// Generate the lexer for the input file and deliver it as the options ask.
  ///
  /// An output file is written only when its lines differ from the generated code, and never
  /// under `--check`.
  fn run(&self) -> Result<(), CliError> {
    let input = fs::read_to_string(&self.input).map_err(CliError::File)?;
    let generated = codegen(&input)?;
    let output = if self.format { rustfmt(generated)? } else { generated };

    let Some(ref path) = self.output else {
      return writeln!(io::stdout().lock(), "{output}").map_err(CliError::Stdout);
    };
    let is_current = match fs::read_to_string(path) {
      // Line endings are not compared, so a checkout that rewrites them stays current.
      Ok(existing) => existing.lines().eq(output.lines()),
      Err(error) if error.kind() == io::ErrorKind::NotFound => false,
      Err(error) => return Err(CliError::File(error)),
    };

    if is_current {
      Ok(())
    } else if self.check {
      Err(CliError::Outdated(path.clone()))
    } else {
      fs::write(path, output).map_err(CliError::File)
    }
  }
}

/// Why the generated code was not delivered.
#[derive(Debug, thiserror::Error)]
enum CliError {
  /// A file could not be read or written. The message names the operation and the path.
  #[error("{0}")]
  File(io::Error),
  /// The input is not a stream of Rust tokens.
  #[error("failed to parse input as Rust code: {0}")]
  Lex(LexError),
  /// The input is not an enum, or the enum does not define a valid lexer.
  #[error("failed to generate a lexer:\n{0}")]
  Generate(GenerateError),
  /// `rustfmt` could not be started or observed.
  #[error("failed to run rustfmt: {0}")]
  Rustfmt(Box<ProcessError>),
  /// `rustfmt` ran and reported a failure.
  #[error("rustfmt did not succeed ({0})")]
  RustfmtStatus(ExitStatus),
  /// `rustfmt` wrote something other than text.
  #[error("failed to parse rustfmt output as UTF-8: {0}")]
  RustfmtOutput(FromUtf8Error),
  /// Under `--check`, the output file differs from the generated code.
  #[error("contents of {} differed from generated code", .0.display())]
  Outdated(PathBuf),
  /// The generated code could not be written to standard output.
  #[error("failed to write the generated code to standard output: {0}")]
  Stdout(io::Error),
}

/// Run the command line, reporting a failure on standard error and through the exit status.
fn main() -> ExitCode {
  let Err(error) = Args::parse().run() else {
    return ExitCode::SUCCESS;
  };
  // When standard error is closed, the exit code is the only report left.
  drop(writeln!(io::stderr().lock(), "error: {error}"));
  ExitCode::FAILURE
}

/// The enum in `input` without its Logos attributes, followed by its `Logos` implementation.
#[allow(
  clippy::single_call_fn,
  reason = "code generation is the step that turns the input text into the output text, apart from the file handling around it"
)]
fn codegen(input: &str) -> Result<String, CliError> {
  let tokens: TokenStream = input.parse().map_err(CliError::Lex)?;

  let stripped = logos_codegen::strip_attributes(tokens.clone()).map_err(|error| CliError::Generate(GenerateError::from(error)))?;
  let implementation = logos_codegen::generate(tokens).map_err(CliError::Generate)?;
  Ok(format!("{stripped}{implementation}"))
}

/// `source` as formatted by the `rustfmt` found in `$PATH`, which reports its own errors on
/// standard error.
#[allow(
  clippy::single_call_fn,
  reason = "formatting runs another program and has its own failures, which `--format` alone brings into play"
)]
fn rustfmt(source: String) -> Result<String, CliError> {
  let mut request = ProcessRequest::new("rustfmt", iter::empty::<&str>());
  request.stdin = InputPolicy::Bytes(source.into_bytes());
  request.stdout = OutputPolicy::Capture;

  let output = SystemEffects
    .execute(&request)
    .map_err(|error| CliError::Rustfmt(Box::new(error)))?;
  if !output.status.success() {
    return Err(CliError::RustfmtStatus(output.status));
  }
  String::from_utf8(output.stdout).map_err(CliError::RustfmtOutput)
}
