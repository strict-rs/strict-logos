//! ASCII tokens lexer with custom error type.
//!
//! Takes tabs-or-spaces separated words or u8 numbers,
//! only accepting ASCII letters.
//!
//! Usage:
//! `cargo run --example custom_error`

// ANCHOR: all
use std::num::IntErrorKind;
use std::num::ParseIntError;

use logos::Lexer;
use logos::Logos;
use strict_test_support::ComparisonFailure;
use strict_test_support::ensure_eq;

/// Errors produced while lexing.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
enum LexingError {
  /// The integer did not fit in a `u8`, or was otherwise invalid.
  InvalidInteger(String),
  /// The character is not an ASCII letter.
  NonAsciiCharacter(char),
  /// Any other unrecognized input.
  #[default]
  Other,
}

/// Error type returned by calling `lex.slice().parse()` to u8.
impl From<ParseIntError> for LexingError {
  fn from(err: ParseIntError) -> Self {
    if matches!(err.kind(), IntErrorKind::PosOverflow | IntErrorKind::NegOverflow) {
      Self::InvalidInteger("overflow error".to_owned())
    } else {
      Self::InvalidInteger("other error".to_owned())
    }
  }
}

impl LexingError {
  /// Report the first character of an unrecognized token.
  #[allow(
    clippy::single_call_fn,
    reason = "the `#[logos(error)]` attribute names this constructor as the error callback"
  )]
  fn from_lexer(lex: &Lexer<'_, Token>) -> Self {
    lex.slice().chars().next().map_or(Self::Other, Self::NonAsciiCharacter)
  }
}

/// Words and `u8` numbers.
#[derive(Debug, Logos, PartialEq, Eq)]
#[logos(error(LexingError, LexingError::from_lexer))]
#[logos(skip r"[ \t]+")]
enum Token {
  /// A run of ASCII letters.
  #[regex(r"[a-zA-Z]+")]
  Word,
  /// A number that fits in a `u8`.
  #[regex(r"[0-9]+", |lex| lex.slice().parse())]
  Integer(u8),
}

/// Each token result with the slice it was lexed from.
type Lexed<'source> = Vec<(Result<Token, LexingError>, &'source str)>;

fn main() -> Result<(), ComparisonFailure<Lexed<'static>, Lexed<'static>>> {
  // 256 overflows u8, since u8's max value is 255.
  // 'é' is not a valid ASCII letter.
  let mut lex = Token::lexer("Hello 256 J\u{e9}rome");
  let mut lexed = Vec::new();
  while let Some(token) = lex.next() {
    lexed.push((token, lex.slice()));
  }

  ensure_eq(
    lexed,
    vec![
      (Ok(Token::Word), "Hello"),
      (Err(LexingError::InvalidInteger("overflow error".to_owned())), "256"),
      (Ok(Token::Word), "J"),
      (Err(LexingError::NonAsciiCharacter('\u{e9}')), "\u{e9}"),
      (Ok(Token::Word), "rome"),
    ],
    "the lexer reports the overflow and the non-ASCII letter and continues after each",
  )
  .map(drop)
}
// ANCHOR_END: all
