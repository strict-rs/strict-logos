use std::fs::read_to_string;
use std::io;
use std::process::Output;

use assert_cmd::Command;
use assert_fs::NamedTempFile;
use assert_fs::fixture::FileWriteStr;
use insta::assert_snapshot;
use predicates::str::contains;
use strict_test_support::PredicateFailure;
use strict_test_support::ensure_that;

const INPUT_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/input.rs");

fn gen_to_file(format: bool) -> NamedTempFile {
  let tempfile = NamedTempFile::new("output.gen.rs").unwrap();

  let mut cmd = Command::cargo_bin("logos-cli").unwrap();
  cmd.arg(INPUT_FILE).arg("--output").arg(tempfile.path());
  if format {
    cmd.arg("--format");
  }

  cmd.assert().success();

  tempfile
}

fn get_features_label() -> &'static str {
  if cfg!(feature = "state_machine_codegen") {
    "state_machine"
  } else {
    "tailcall"
  }
}

#[test]
fn test_codegen() {
  let tempfile = gen_to_file(false);

  let output = read_to_string(tempfile).expect("Unable to read output file");

  assert_snapshot!(format!("{}-nofmt", get_features_label()), output);
}

#[test]
fn test_codegen_check() {
  let tempfile = gen_to_file(false);

  Command::cargo_bin("logos-cli")
    .unwrap()
    .arg(INPUT_FILE)
    .arg("--check")
    .arg("--output")
    .arg(tempfile.path())
    .assert()
    .success();
}

#[test]
fn test_codegen_check_format() {
  let tempfile = gen_to_file(true);

  Command::cargo_bin("logos-cli")
    .unwrap()
    .arg(INPUT_FILE)
    .arg("--format")
    .arg("--check")
    .arg("--output")
    .arg(tempfile.path())
    .assert()
    .success();
}

#[test]
fn test_codegen_fail_check() {
  let tempfile = NamedTempFile::new("output.gen.rs").unwrap();

  tempfile.write_str("some random data").unwrap();

  Command::cargo_bin("logos-cli")
    .unwrap()
    .arg(INPUT_FILE)
    .arg("--check")
    .arg("--output")
    .arg(tempfile.path())
    .assert()
    .failure();
}

#[test]
fn test_check_requires_output() {
  Command::cargo_bin("logos-cli")
    .unwrap()
    .arg(INPUT_FILE)
    .arg("--check")
    .assert()
    .failure()
    .stderr(contains("--output"));
}

/// Raw codegen, CLI-formatted codegen, and the formatter's reference output.
type FormatOutputs = (Output, Output, Output);

/// Failure to execute or compare the formatting commands.
#[derive(Debug, thiserror::Error)]
enum FormatTestError {
  /// A command could not complete.
  #[error("run logos-cli or rustfmt")]
  Command(#[from] io::Error),
  /// The command outcomes differed from the formatting contract.
  #[error(transparent)]
  Outputs(#[from] Box<PredicateFailure<FormatOutputs>>),
}

#[test]
fn test_codegen_format() -> Result<(), FormatTestError> {
  let generated = Command::new(env!("CARGO_BIN_EXE_logos-cli")).arg(INPUT_FILE).output()?;
  let formatted = Command::new(env!("CARGO_BIN_EXE_logos-cli"))
    .arg(INPUT_FILE)
    .arg("--format")
    .output()?;
  let reference = Command::new("rustfmt").write_stdin(generated.stdout.as_slice()).output()?;

  ensure_that(
    (generated, formatted, reference),
    "logos-cli formats its generated source with the active rustfmt",
    |(generated, formatted, reference)| {
      // The CLI adds a terminating newline when writing the formatter output to stdout.
      let formatted_source = formatted.stdout.strip_suffix(b"\n");
      generated.status.success()
        && formatted.status.success()
        && reference.status.success()
        && formatted_source == Some(reference.stdout.as_slice())
        && formatted.stdout != generated.stdout
    },
  )
  .map(drop)
  .map_err(|failure| FormatTestError::from(Box::new(failure)))
}
