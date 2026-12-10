//! Print line and column positions for each word in a file.
//!
//! Usage:
//! `cargo run --example extras <path/to/file>`
//!
//! Example:
//! `cargo run --example extras Cargo.toml`
//!
//! This is a small example on how to use
//! [`Extras`](https://docs.rs/logos/latest/logos/trait.Logos.html#associatedtype.Extras)
//! to convey some (mutable) internal state from token to token.
//!
//! Here, the extras will be a tuple with the following fields:
//!
//! + 0. the line number;
//! + 1. the char index of the current line.
//!
//! From then, one can easily compute the column number of some token by computing:
//!
//! ```rust,no_run,no_playground
//! fn get_column(lex: &Lexer<'_, Token>) -> usize {
//!     lex.span().start.saturating_sub(lex.extras().1)
//! }
//! ```

// ANCHOR: all
use std::env;
use std::fs;
use std::io;
use std::io::Write as _;
use std::path::PathBuf;

use logos::Lexer;
use logos::Logos;
use logos::Skip;

// ANCHOR: callbacks
/// Update the line count and the char index.
#[allow(
  clippy::single_call_fn,
  reason = "the newline skip pattern names this callback so the book can show it separately"
)]
const fn newline_callback(lex: &mut Lexer<'_, Token>) -> Skip {
  let line_start = lex.span().end;
  let extras = lex.extras_mut();
  extras.0 = extras.0.saturating_add(1);
  extras.1 = line_start;
  Skip
}

/// Compute the line and column position for the current word.
#[allow(
  clippy::single_call_fn,
  reason = "the `Word` token names this callback so the book can show it separately"
)]
const fn word_callback(lex: &Lexer<'_, Token>) -> (usize, usize) {
  let line = lex.extras().0;
  let column = lex.span().start.saturating_sub(lex.extras().1);

  (line, column)
}
// ANCHOR_END: callbacks

// ANCHOR: tokens
/// Simple tokens to retrieve words and their location.
#[derive(Debug, Logos)]
#[logos(extras = (usize, usize))]
#[logos(skip(r"\n", newline_callback))]
enum Token {
  /// A word with its line and column.
  #[regex(r"\w+", word_callback)]
  Word((usize, usize)),
}
// ANCHOR_END: tokens

/// Why the example could not print the word positions.
#[derive(Debug, thiserror::Error)]
enum ExampleError {
  /// No file was named on the command line.
  #[error("expected a file argument")]
  MissingArgument,
  /// The file could not be read.
  #[error("failed to read {}", path.display())]
  Read {
    /// File that could not be read.
    path:   PathBuf,
    /// Reason the read failed.
    #[source]
    source: io::Error,
  },
  /// A position could not be written to standard output.
  #[error("failed to write to standard output")]
  Write(#[source] io::Error),
}

/// Print the position of every word in the file named by the first argument.
fn main() -> Result<(), ExampleError> {
  let path = env::args_os().nth(1).map(PathBuf::from).ok_or(ExampleError::MissingArgument)?;
  let src = fs::read_to_string(&path).map_err(|source| ExampleError::Read {
    path,
    source,
  })?;

  let mut stdout = io::stdout().lock();
  let mut lex = Token::lexer(src.as_str());

  while let Some(token) = lex.next() {
    if let Ok(Token::Word((line, column))) = token {
      writeln!(stdout, "Word '{}' found at ({line}, {column})", lex.slice()).map_err(ExampleError::Write)?;
    }
  }
  Ok(())
}
// ANCHOR_END: all
