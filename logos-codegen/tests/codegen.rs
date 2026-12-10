//! Lexers generated for the fixtures under `tests/data/codegen` match their snapshots.

/// Generate each fixture with the code generator of this build and compare the formatted output.
#[cfg(test)]
mod tests {
  use std::fs;
  use std::io;
  use std::path::Path;

  use logos_codegen::GenerateError;
  use strict_test_support::TestFailure;
  use strict_test_support::ensure_snapshot;

  /// Name of the code generator this build uses, as it appears in snapshot names.
  const CODEGEN: &str = if cfg!(feature = "state_machine_codegen") {
    "state_machine"
  } else {
    "tailcall"
  };

  /// Why a fixture could not be compared with its snapshot.
  #[derive(Debug, thiserror::Error)]
  enum CodegenTestError {
    /// The fixture could not be read.
    #[error("failed to read the fixture: {0}")]
    Read(#[from] io::Error),
    /// The fixture is not a stream of Rust tokens.
    #[error("the fixture is not Rust tokens: {0}")]
    Lex(#[from] proc_macro2::LexError),
    /// The generated code does not parse as a Rust file.
    #[error("the generated code does not parse: {0}")]
    Parse(#[from] syn::Error),
    /// The formatted code differs from its snapshot.
    #[error(transparent)]
    Snapshot(#[from] TestFailure),
  }

  /// Generate `tests/data/codegen/<fixture>.rs` as the derive would, including the compile errors
  /// of an invalid lexer, and compare the formatted code with its snapshot.
  fn ensure_codegen(fixture: &str) -> Result<(), CodegenTestError> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let input = fs::read_to_string(manifest.join("tests/data/codegen").join(format!("{fixture}.rs")))?;

    let generated = logos_codegen::generate(input.parse()?).unwrap_or_else(GenerateError::into_compile_errors);
    let formatted = prettyplease::unparse(&syn::parse_file(&generated.to_string())?);

    let snapshot = manifest
      .join("tests/snapshots")
      .join(format!("codegen__{fixture}-{CODEGEN}.snap"));
    ensure_snapshot(&formatted, &snapshot, "the generated lexer matches its snapshot")?;
    Ok(())
  }

  #[test]
  fn simple() -> Result<(), CodegenTestError> {
    ensure_codegen("simple")
  }

  #[test]
  fn no_error_lut() -> Result<(), CodegenTestError> {
    ensure_codegen("no_error_lut")
  }

  #[test]
  fn skip_callback() -> Result<(), CodegenTestError> {
    ensure_codegen("skip_callback")
  }

  #[test]
  fn skip_callback_failure() -> Result<(), CodegenTestError> {
    ensure_codegen("skip_callback_failure")
  }

  #[test]
  fn error_callback0() -> Result<(), CodegenTestError> {
    ensure_codegen("error_callback0")
  }

  #[test]
  fn error_callback1() -> Result<(), CodegenTestError> {
    ensure_codegen("error_callback1")
  }

  #[test]
  fn error_callback_failure() -> Result<(), CodegenTestError> {
    ensure_codegen("error_callback_failure")
  }

  #[test]
  fn prio_conflict() -> Result<(), CodegenTestError> {
    ensure_codegen("prio_conflict")
  }

  #[test]
  fn illegal_utf8() -> Result<(), CodegenTestError> {
    ensure_codegen("illegal_utf8")
  }

  #[test]
  fn explicit_lifetime0() -> Result<(), CodegenTestError> {
    ensure_codegen("explicit_lifetime0")
  }

  #[test]
  fn explicit_lifetime1() -> Result<(), CodegenTestError> {
    ensure_codegen("explicit_lifetime1")
  }

  #[test]
  fn multiple_lifetime_failure() -> Result<(), CodegenTestError> {
    ensure_codegen("multiple_lifetime_failure")
  }

  #[test]
  fn explicit_lifetime_not_found() -> Result<(), CodegenTestError> {
    ensure_codegen("explicit_lifetime_not_found")
  }
}
