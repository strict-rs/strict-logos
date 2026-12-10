//! Simple 1D array language with sum and product operators
//! and predefined variables.
//!
//! Demonstrates the explicit lifetime attribute by storing borrows of
//! the variable environment within multiple lexers in different threads.
//!
//! Usage:
//! `cargo run --example array_language <path/to/file>`
//!
//! Example:
//! `cargo run --example array_language examples/array_program.txt`

// ANCHOR: all
use std::collections::HashMap;
use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::io::Write as _;
use std::mem;
use std::num::ParseIntError;
use std::path::PathBuf;
use std::thread;

use logos::Lexer;
use logos::Logos;

// ANCHOR: error_type
/// Token error type, tied to the lifetime of the source.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
enum LexingError<'s> {
  /// A character that starts no token.
  UnknownSymbol(&'s str),
  /// A number that does not fit in an `i128`.
  InvalidInteger {
    /// Reason the number was rejected.
    err:    ParseIntError,
    /// Text of the number.
    source: &'s str,
  },
  /// A name that is not in the environment.
  UnknownVariable(&'s str),
  /// Any other error.
  #[default]
  Other,
}
// ANCHOR_END: error_type

impl fmt::Display for LexingError<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::UnknownSymbol(symbol) => write!(f, "unknown symbol `{symbol}`"),
      Self::InvalidInteger {
        ref err,
        source,
      } => write!(f, "int error in source `{source}`: {err}"),
      Self::UnknownVariable(name) => write!(f, "unknown variable `{name}`"),
      Self::Other => f.write_str("unknown error"),
    }
  }
}

// ANCHOR: environment
/// Values of the predefined variables, by name.
type Environment = HashMap<String, Vec<i128>>;
// ANCHOR_END: environment

// ANCHOR: callbacks
/// Parse lexer slice as an i128
#[allow(
  clippy::single_call_fn,
  reason = "the `Number` token names this callback so the book can show it with the other callbacks"
)]
fn number_callback<'s>(lex: &Lexer<'s, Token<'_>>) -> Result<i128, LexingError<'s>> {
  let source = lex.slice();
  source.parse().map_err(|err| LexingError::InvalidInteger {
    err,
    source,
  })
}

/// Look up the lexer slice in the variable environment,
/// yielding a borrow of the variable's value.
#[allow(
  clippy::single_call_fn,
  reason = "the `Array` token names this callback so the book can show it with the other callbacks"
)]
fn var_callback<'s, 'a>(lex: &Lexer<'s, Token<'a>>) -> Result<&'a [i128], LexingError<'s>> {
  let environment = *lex.extras();
  environment
    .get(lex.slice())
    .map(Vec::as_slice)
    .ok_or_else(|| LexingError::UnknownVariable(lex.slice()))
}
// ANCHOR_END: callbacks

// ANCHOR: tokens
/// Tokens of an array program line.
#[derive(Debug, Logos)]
#[logos(lifetime = none)]
#[logos(error(LexingError<'s>, |lex| LexingError::UnknownSymbol(lex.slice())))]
#[logos(extras = &'a Environment)]
#[logos(skip " +")]
enum Token<'a> {
  /// A number to append.
  #[regex(r"\-?[0-9]+", number_callback)]
  Number(i128),
  /// A variable whose elements to append.
  #[regex(r"[[:alpha:]][[:alnum:]]*", var_callback)]
  Array(&'a [i128]),
  /// Replace the elements with their product.
  #[token("*")]
  Product,
  /// Replace the elements with their sum.
  #[token("+")]
  Sum,
  /// Reverse the elements.
  #[token("~")]
  Reverse,
}
// ANCHOR_END: tokens

/// A sum or product does not fit in an `i128`.
#[derive(Debug, thiserror::Error)]
#[error("arithmetic overflow")]
struct Overflow;

// ANCHOR: evaluate
/// Evaluate a sequence of tokens to produce an array.
#[allow(
  clippy::single_call_fn,
  reason = "evaluation is the interpreter step that the book shows separately from lexing"
)]
fn evaluate(tokens: &[Token<'_>]) -> Result<Vec<i128>, Overflow> {
  let mut accumulator = Vec::new();
  for tok in tokens {
    match *tok {
      Token::Number(n) => accumulator.push(n),
      Token::Array(arr) => accumulator.extend(arr),
      Token::Product => {
        let product = mem::take(&mut accumulator)
          .into_iter()
          .try_fold(1, i128::checked_mul)
          .ok_or(Overflow)?;
        accumulator.push(product);
      }
      Token::Sum => {
        let sum = mem::take(&mut accumulator)
          .into_iter()
          .try_fold(0, i128::checked_add)
          .ok_or(Overflow)?;
        accumulator.push(sum);
      }
      Token::Reverse => accumulator.reverse(),
    }
  }
  Ok(accumulator)
}
// ANCHOR_END: evaluate

/// Why the example could not evaluate the program.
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
  /// The thread lexing a line panicked.
  #[error("the thread lexing line {line} panicked")]
  Thread {
    /// One-based number of the line.
    line: usize,
  },
  /// A line's result could not be written.
  #[error("failed to write the output")]
  Write(#[from] io::Error),
}

/// Tokens of one line, or the first lexing error rendered as text.
type LineTokens<'a> = Result<Vec<Token<'a>>, String>;

// ANCHOR: lex_file
/// Read the given file and lex each line, returning the results.
/// For each line, a lexer is created on a new thread.
/// The environment is shared between all lexers.
#[allow(
  clippy::single_call_fn,
  reason = "lexing the file on scoped threads is the step that demonstrates the explicit lifetime attribute"
)]
fn lex_file(path: PathBuf, env: &Environment) -> Result<Vec<LineTokens<'_>>, ExampleError> {
  let source = fs::read_to_string(&path).map_err(|source| ExampleError::Read {
    path,
    source,
  })?;
  thread::scope(|scope| {
    // Start every thread before joining the first one.
    let mut handles = Vec::new();
    for line in source.lines() {
      handles.push(scope.spawn(|| {
        let lexer = Token::lexer_with_extras(line, env);
        // Convert the lexer errors to strings before returning,
        // because the source is scoped to this function.
        lexer.map(|res| res.map_err(|error| error.to_string())).collect()
      }));
    }
    handles
      .into_iter()
      .enumerate()
      .map(|(index, handle)| {
        handle.join().map_err(|_payload| ExampleError::Thread {
          line: index.saturating_add(1),
        })
      })
      .collect()
  })
}
// ANCHOR_END: lex_file

fn main() -> Result<(), ExampleError> {
  let path = env::args_os().nth(1).map(PathBuf::from).ok_or(ExampleError::MissingArgument)?;
  let env = Environment::from([
    ("NAT".to_owned(), (1..=10).collect()),
    ("EVEN".to_owned(), (2..=20).step_by(2).collect()),
    ("ODD".to_owned(), (1..=20).step_by(2).collect()),
    ("PRIME".to_owned(), vec![2, 3, 5, 7, 11, 13, 17, 19, 23, 29]),
    ("FIB".to_owned(), vec![0, 1, 1, 2, 3, 5, 8, 13, 21, 34]),
    ("POW2".to_owned(), (0..=10).map(|n| 2_i128.pow(n)).collect()),
  ]);

  let mut stdout = io::stdout().lock();
  let mut stderr = io::stderr().lock();
  for res in lex_file(path, &env)? {
    match res.map(|tokens| evaluate(&tokens)) {
      Ok(Ok(numbers)) => {
        let rendered: Vec<String> = numbers.iter().map(ToString::to_string).collect();
        writeln!(stdout, "[{}]", rendered.join(", "))?;
      }
      Ok(Err(overflow)) => writeln!(stderr, "{overflow}")?,
      Err(message) => writeln!(stderr, "{message}")?,
    }
  }
  Ok(())
}
// ANCHOR_END: all
