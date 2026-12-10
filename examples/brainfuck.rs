//! Brainfuck interpreter written in Rust, using Logos.
//!
//! Usage:
//! `cargo run --example brainfuck <path/to/file>`
//!
//! Example:
//! `cargo run --example brainfuck examples/hello_world.bf`
//!
//! Brainfuck is an esoteric programming language that only
//! uses 8 single-character commands:
//! - '>';
//! - '<';
//! - '+';
//! - '-';
//! - '.';
//! - ',';
//! - '[';
//! - and ']'.
//!
//! Despite being very hard to use in practice, this makes
//! this language very simple to interpret. The following code
//! defines an [`execute`] function that runs Brainfuck code.
//!
//! Logos is used here to directly transform the code stream
//! into meaningful `Op` operations (or commands).
//!
//! More details can be found on Wikipedia:
//! <https://en.wikipedia.org/wiki/Brainfuck>.
//!
//! or on <http://brainfuck.org/>.

// ANCHOR: all
use std::env;
use std::fs;
use std::io;
use std::io::Read as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::slice;

use logos::Logos;

// ANCHOR: tokens
/// Each [`Op`] variant is a single character.
#[derive(Debug, Clone, Copy, Logos)]
// skip all non-op characters
#[logos(skip(".|\n", priority = 0))]
enum Op {
  /// Increment pointer.
  #[token(">")]
  IncPointer,
  /// Decrement pointer.
  #[token("<")]
  DecPointer,
  /// Increment data at pointer.
  #[token("+")]
  IncData,
  /// Decrement data at pointer.
  #[token("-")]
  DecData,
  /// Output data at pointer.
  #[token(".")]
  OutData,
  /// Input (read) to data at pointer.
  #[token(",")]
  InpData,
  /// Conditionally jump to matching `']'`.
  #[token("[")]
  CondJumpForward,
  /// Conditionally jump to matching `'['`.
  #[token("]")]
  CondJumpBackward,
}
// ANCHOR_END: tokens

/// Size of the data tape, the minimum the language recommends.
const TAPE_LENGTH: usize = 30_000;

/// Why a Brainfuck program could not run to completion.
#[derive(Debug, thiserror::Error)]
pub enum ExecutionError {
  /// The code contains input the lexer does not accept.
  #[error("unrecognized input at byte {position}")]
  Lex {
    /// Byte offset of the input.
    position: usize,
  },
  /// A `]` has no matching `[`.
  #[error("unexpected conditional backward jump at operation {position}, does not match any '['")]
  UnmatchedBackward {
    /// Index of the unmatched operation.
    position: usize,
  },
  /// One or more `[` have no matching `]`.
  #[error("unmatched conditional forward jumps at operations {positions:?}, expecting a closing ']' for each of them")]
  UnmatchedForward {
    /// Indexes of the unmatched operations.
    positions: Vec<usize>,
  },
  /// The data pointer moved off the tape.
  #[error("operation {position} moves the data pointer off the tape")]
  PointerOutOfBounds {
    /// Index of the operation that moved the pointer.
    position: usize,
  },
  /// A byte could not be read from standard input.
  #[error("failed to read a byte from standard input")]
  Input(#[source] io::Error),
  /// A byte could not be written to standard output.
  #[error("failed to write a byte to standard output")]
  Output(#[source] io::Error),
}

/// Why the example could not run the program.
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
  /// The program failed.
  #[error(transparent)]
  Execution(#[from] ExecutionError),
}

/// For each operation, the index of its matching jump, or its own index when it is not a jump.
#[allow(
  clippy::single_call_fn,
  reason = "matching the jumps is a separate pass that runs before execution starts"
)]
fn match_jumps(operations: &[Op]) -> Result<Vec<usize>, ExecutionError> {
  let mut jumps: Vec<usize> = (0..operations.len()).collect();
  let mut open = Vec::new();

  for (position, op) in operations.iter().enumerate() {
    match *op {
      Op::CondJumpForward => open.push(position),
      Op::CondJumpBackward => {
        let start = open.pop().ok_or(ExecutionError::UnmatchedBackward {
          position,
        })?;
        if let Some(jump) = jumps.get_mut(start) {
          *jump = position;
        }
        if let Some(jump) = jumps.get_mut(position) {
          *jump = start;
        }
      }
      Op::IncPointer | Op::DecPointer | Op::IncData | Op::DecData | Op::OutData | Op::InpData => {}
    }
  }

  if open.is_empty() {
    Ok(jumps)
  } else {
    Err(ExecutionError::UnmatchedForward {
      positions: open
    })
  }
}

/// Execute Brainfuck code from a string slice.
///
/// # Errors
///
/// Returns an [`ExecutionError`] for unrecognized input, unmatched jumps, a pointer that leaves
/// the tape, and failed input or output.
#[allow(
  clippy::single_call_fn,
  reason = "`execute` is the interpreter that the module documentation presents; `main` only reads its input"
)]
pub fn execute(code: &str) -> Result<(), ExecutionError> {
  let mut operations = Vec::new();
  for (op, span) in Op::lexer(code).spanned() {
    operations.push(op.map_err(|()| ExecutionError::Lex {
      position: span.start
    })?);
  }
  let jumps = match_jumps(&operations)?;

  let mut tape = vec![0_u8; TAPE_LENGTH];
  let mut pointer: usize = 0;

  // ANCHOR: fsm
  let mut position: usize = 0;
  // True program execution.
  while let Some(op) = operations.get(position) {
    let off_tape = ExecutionError::PointerOutOfBounds {
      position,
    };
    match *op {
      Op::IncPointer => pointer = pointer.checked_add(1).ok_or(off_tape)?,
      Op::DecPointer => pointer = pointer.checked_sub(1).ok_or(off_tape)?,
      Op::IncData => {
        let cell = tape.get_mut(pointer).ok_or(off_tape)?;
        *cell = cell.wrapping_add(1);
      }
      Op::DecData => {
        let cell = tape.get_mut(pointer).ok_or(off_tape)?;
        *cell = cell.wrapping_sub(1);
      }
      Op::OutData => {
        let cell = tape.get(pointer).ok_or(off_tape)?;
        io::stdout().write_all(&[*cell]).map_err(ExecutionError::Output)?;
      }
      Op::InpData => {
        let cell = tape.get_mut(pointer).ok_or(off_tape)?;
        io::stdin().read_exact(slice::from_mut(cell)).map_err(ExecutionError::Input)?;
      }
      Op::CondJumpForward | Op::CondJumpBackward => {
        // A forward jump is taken on a zero cell and a backward jump on a non-zero cell.
        let jumps_here = matches!(*op, Op::CondJumpForward) == (*tape.get(pointer).ok_or(off_tape)? == 0);
        if jumps_here && let Some(&target) = jumps.get(position) {
          position = target;
        }
      }
    }
    position = position.saturating_add(1);
  }
  // ANCHOR_END: fsm
  io::stdout().flush().map_err(ExecutionError::Output)
}

fn main() -> Result<(), ExampleError> {
  let path = env::args_os().nth(1).map(PathBuf::from).ok_or(ExampleError::MissingArgument)?;
  let src = fs::read_to_string(&path).map_err(|source| ExampleError::Read {
    path,
    source,
  })?;

  execute(src.as_str()).map_err(ExampleError::from)
}
// ANCHOR_END: all
