use logos::Lexer;
use logos::Logos;
use logos::Span;
use strict_test_support::ComparisonFailure;
use strict_test_support::ensure_eq;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Logos)]
enum Outer {
  #[token("\"")]
  StartString,

  #[regex(r"\p{White_Space}")]
  WhiteSpace,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Logos)]
enum Inner {
  #[regex(r#"[^\\"]+"#)]
  Text,

  #[token("\\n")]
  EscapedNewline,

  #[regex(r"\\u\{[^}]*\}")]
  EscapedCodepoint,

  #[regex(r"\\[0-7]{1,3}")]
  EscapedOctal,

  #[token(r#"\""#)]
  EscapedQuote,

  #[token("\"")]
  EndString,
}

#[test]
fn main() {
  let s = r#""Hello W\u{00f4}rld\n""#;
  let mut outer = Outer::lexer(s);

  // The outer lexer has picked up the initial quote character
  assert_eq!(outer.next(), Some(Ok(Outer::StartString)));

  // We've entered a string, parser creates sublexer
  let mut inner = outer.morph();
  assert_eq!(inner.next(), Some(Ok(Inner::Text)));
  assert_eq!(inner.next(), Some(Ok(Inner::EscapedCodepoint)));
  assert_eq!(inner.next(), Some(Ok(Inner::Text)));
  assert_eq!(inner.next(), Some(Ok(Inner::EscapedNewline)));
  assert_eq!(inner.next(), Some(Ok(Inner::EndString)));

  // We've exited the string, parser returns to outer lexer
  outer = inner.morph();
  assert_eq!(outer.next(), None);
}

enum Modes<'source> {
  Outer(Lexer<'source, Outer>),
  Inner(Lexer<'source, Inner>),
}

impl<'source> Modes<'source> {
  fn new(s: &'source str) -> Self {
    Self::Outer(Outer::lexer(s))
  }
}

#[derive(Debug, PartialEq, Eq)]
enum Tokens {
  InnerToken(Inner),
  OuterToken(Outer),
}

struct ModeBridge<'source> {
  mode: Modes<'source>,
}

// Clones as we switch between modes
impl<'source> Iterator for ModeBridge<'source> {
  type Item = Result<Tokens, ()>;
  fn next(&mut self) -> Option<Self::Item> {
    use Tokens::*;
    match &mut self.mode {
      Modes::Inner(inner) => {
        let result = inner.next();
        if Some(Ok(Inner::EndString)) == result {
          self.mode = Modes::Outer(inner.to_owned().morph());
        }
        result.map(|inner| inner.map(InnerToken))
      }
      Modes::Outer(outer) => {
        let result = outer.next();
        if Some(Ok(Outer::StartString)) == result {
          self.mode = Modes::Inner(outer.to_owned().morph());
        }
        result.map(|outer| outer.map(OuterToken))
      }
    }
  }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
struct CountA(usize);

#[derive(Copy, Clone, Debug, Eq, PartialEq, Logos)]
#[logos(extras = CountA, skip " ")]
enum First {
  #[token("a", |lex| lex.extras.0 = lex.extras.0.saturating_add(1))]
  A,
  #[token("b")]
  B,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Logos)]
#[logos(extras = String)]
enum Second {
  #[token("b")]
  B,
  #[token(".")]
  Dot,
  #[token("...")]
  Ellipsis,
}

/// Token before the mode switch, retained span and extras, and next token.
type Transition<Token, Extras> = (Option<Result<First, ()>>, Span, Extras, Option<Result<Token, ()>>);

/// Observed and expected values for a mode transition.
type TransitionFailure<Token, Extras> = ComparisonFailure<Transition<Token, Extras>, Transition<Token, Extras>>;

#[test]
fn morph_with_extras_replaces_extras_and_keeps_span() -> Result<(), TransitionFailure<Second, String>> {
  let mut first = First::lexer(" ab");
  let before = first.next();
  let mut second = first.morph_with_extras::<Second>(String::from("hello"));
  let span = second.span();
  let after = second.next();

  ensure_eq(
    (before, span, second.extras, after),
    (Some(Ok(First::A)), 1..2, String::from("hello"), Some(Ok(Second::B))),
    "replacement extras and cursor across a mode switch",
  )
  .map(drop)
}

#[test]
fn morph_map_extras_carries_state() -> Result<(), TransitionFailure<Second, String>> {
  let mut first = First::lexer_with_extras(" ab", CountA(1));
  let before = first.next();
  let prefix = String::from("saw ");
  let mut second = first.morph_map_extras::<Second, _>(|count| prefix + &count.0.to_string());
  let span = second.span();
  let after = second.next();

  ensure_eq(
    (before, span, second.extras, after),
    (Some(Ok(First::A)), 1..2, String::from("saw 2"), Some(Ok(Second::B))),
    "mapping consumes its capture and carries the old extras forward",
  )
  .map(drop)
}

#[test]
fn morph_default_extras_resets_extras() -> Result<(), TransitionFailure<First, CountA>> {
  let mut first = First::lexer_with_extras(" ab", CountA(1));
  let before = first.next();
  let mut reset = first.morph_default_extras::<First>();

  ensure_eq(
    (before, reset.span(), reset.extras, reset.next()),
    (Some(Ok(First::A)), 1..2, CountA::default(), Some(Ok(First::B))),
    "default extras and cursor across a mode switch",
  )
  .map(drop)
}

#[test]
fn morph_preserves_partial_input_mode() -> Result<(), TransitionFailure<Second, Span>> {
  let mut partial = Lexer::<First>::new_partial(" a.");
  let before = partial.next();
  let mut partial = partial.morph_default_extras::<Second>();
  let retained = partial.span();
  let after = partial.next();

  let mut full = First::lexer(" a.");
  let before_full = full.next();
  let mut full = full.morph_default_extras::<Second>();
  let retained_full = full.span();
  let after_full = full.next();

  ensure_eq(
    (before, retained, partial.span(), after),
    (Some(Ok(First::A)), 1..2, 2..2, None),
    "partial input retains the previous span and waits for a complete token",
  )?;
  ensure_eq(
    (before_full, retained_full, full.span(), after_full),
    (Some(Ok(First::A)), 1..2, 2..3, Some(Ok(Second::Dot))),
    "the same suffix is a complete token in full-input mode",
  )
  .map(drop)
}

#[test]
fn iterating_modes() {
  use Inner::*;
  use Tokens::*;
  let s = r#""Hello W\u{00f4}\162ld\n""#;
  let moded = ModeBridge {
    mode: Modes::new(s)
  };

  let results: Vec<Result<Tokens, ()>> = moded.collect();
  let expect = vec![
    Ok(OuterToken(Outer::StartString)),
    Ok(InnerToken(Text)),
    Ok(InnerToken(EscapedCodepoint)),
    Ok(InnerToken(EscapedOctal)),
    Ok(InnerToken(Text)),
    Ok(InnerToken(EscapedNewline)),
    Ok(InnerToken(EndString)),
  ];
  assert_eq!(results, expect);
}
