//! Checks shared by the Logos integration tests.

use std::ops::Range;

use logos::Logos;
use logos::source::Source;
use strict_test_support::ComparisonFailure;
use strict_test_support::ensure_eq;

/// One token as a lexer reports it: the result, its slice and its span.
pub type Lexeme<'source, Token> = (
  Result<Token, <Token as Logos<'source>>::Error>,
  <<Token as Logos<'source>>::Source as Source>::Slice<'source>,
  Range<usize>,
);

/// Both whole values of an observation that differs from what a test expects.
pub type Mismatch<Observation> = Box<ComparisonFailure<Observation, Observation>>;

/// What a test observed beside what it expects, or both when they differ.
pub type Checked<Observation> = Result<(Observation, Observation), Mismatch<Observation>>;

/// Outcome of a test that compares observations of one type with the values it expects.
pub type Compared<Observation> = Result<(), Mismatch<Observation>>;

/// Outcome of a test that only compares lexer runs with the tokens it expects.
pub type LexTest<'source, Token> = Compared<Vec<Lexeme<'source, Token>>>;

/// Compare what a test observed with what it expects, keeping both whole on either outcome.
///
/// # Errors
///
/// Returns both values when they differ.
#[allow(
  clippy::single_call_fn,
  reason = "the integration tests call this for every comparison that is not a whole lexer run"
)]
pub fn ensure_observed<Observation: PartialEq>(
  observed: Observation,
  expected: Observation,
  context: &'static str,
) -> Checked<Observation> {
  ensure_eq(observed, expected, context).map_err(Box::new)
}

/// Lex all of `source` and compare every token, slice and span with `expected`.
///
/// # Errors
///
/// Returns both complete token lists when they differ.
pub fn ensure_lex<'source, Token>(
  source: &'source Token::Source,
  expected: &[Lexeme<'source, Token>],
) -> Checked<Vec<Lexeme<'source, Token>>>
where
  Token: Logos<'source> + Clone + PartialEq,
  Token::Extras: Default,
{
  let mut lexer = Token::lexer(source);
  let mut tokens = Vec::new();
  while let Some(token) = lexer.next() {
    tokens.push((token, lexer.slice(), lexer.span()));
  }

  ensure_observed(
    tokens,
    expected.to_vec(),
    "the lexer produces the expected tokens, slices and spans",
  )
}
