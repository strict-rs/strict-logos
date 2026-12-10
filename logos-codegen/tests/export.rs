//! Diagrams written by `#[logos(export_dir = ...)]` match their snapshots.

#![cfg(feature = "debug")]

/// Generate each fixture with its export directory moved into a temporary directory, then compare
/// the written diagrams.
#[cfg(test)]
mod tests {
  use std::fs;
  use std::io;
  use std::path::Path;
  use std::path::PathBuf;

  use logos_codegen::GenerateError;
  use proc_macro2::TokenStream;
  use strict_test_support::TempDir;
  use strict_test_support::TestFailure;
  use strict_test_support::ensure_snapshot;

  /// Why an exported diagram could not be compared with its snapshot.
  #[derive(Debug, thiserror::Error)]
  enum ExportTestError {
    /// A file could not be read.
    #[error("failed to read {}: {source}", path.display())]
    Read {
      /// The file.
      path:   PathBuf,
      /// Why it could not be read.
      source: io::Error,
    },
    /// The fixture is not a stream of Rust tokens.
    #[error("the fixture is not Rust tokens: {0}")]
    Lex(#[from] proc_macro2::LexError),
    /// The temporary directory has no UTF-8 path to write into the fixture.
    #[error("the temporary directory {} is not valid UTF-8", .0.display())]
    NonUtf8Path(PathBuf),
    /// The fixture does not describe a valid lexer.
    #[error(transparent)]
    Generate(#[from] GenerateError),
    /// The temporary directory could not be created or a diagram differs from its snapshot.
    #[error(transparent)]
    Fixture(#[from] TestFailure),
  }

  /// The contents of `path`.
  fn read(path: &Path) -> Result<String, ExportTestError> {
    fs::read_to_string(path).map_err(|source| ExportTestError::Read {
      path: path.to_owned(),
      source,
    })
  }

  /// Generate `tests/data/export/complex/input.rs`, whose export directory is
  /// `complex_export_tmp`, and compare the DOT and Mermaid diagrams with their snapshots.
  #[test]
  fn complex() -> Result<(), ExportTestError> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let input = read(&manifest.join("tests/data/export/complex/input.rs"))?;

    let export_dir = TempDir::new("complex")?;
    let export_path = export_dir
      .path()
      .to_str()
      .ok_or_else(|| ExportTestError::NonUtf8Path(export_dir.path().to_owned()))?;
    let relocated = input.replace("\"complex_export_tmp\"", &format!("\"{}\"", export_path.escape_default()));
    // Generating writes the diagrams; the implementation itself is compared by the codegen tests.
    let _implementation: TokenStream = logos_codegen::generate(relocated.parse()?)?;

    let snapshots = manifest.join("tests/snapshots");
    let dot = read(&export_dir.path().join("complex.dot"))?;
    ensure_snapshot(
      &dot,
      &snapshots.join("export__complex-dot.snap"),
      "the DOT diagram matches its snapshot",
    )?;
    let mermaid = read(&export_dir.path().join("complex.mmd"))?;
    ensure_snapshot(
      &mermaid,
      &snapshots.join("export__complex-mmd.snap"),
      "the Mermaid diagram matches its snapshot",
    )?;
    Ok(())
  }
}
