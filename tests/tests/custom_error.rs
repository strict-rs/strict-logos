//! A lexer reports failures through a custom error type and through an error callback.

#[cfg(test)]
mod tests {
  use std::num::IntErrorKind;
  use std::num::ParseIntError;

  use logos::Lexer;
  use logos::Logos;
  use tests::Compared;
  use tests::LexTest;
  use tests::ensure_lex;
  use tests::ensure_observed;

  #[derive(Debug, Clone, PartialEq, Default)]
  enum LexingError {
    NumberTooLong,
    NumberNotEven(u32),
    UnrecognisedCharacter(char),
    #[default]
    Other,
  }

  impl From<ParseIntError> for LexingError {
    fn from(error: ParseIntError) -> Self {
      if *error.kind() == IntErrorKind::PosOverflow {
        Self::NumberTooLong
      } else {
        Self::Other
      }
    }
  }

  impl LexingError {
    #[allow(
      clippy::single_call_fn,
      reason = "the error callback of `Token` is an associated function named in its `#[logos(error(...))]` attribute"
    )]
    fn unrecognised_character<'src>(lexer: &Lexer<'src, Token<'src>>) -> Self {
      lexer.slice().chars().next().map_or(Self::Other, Self::UnrecognisedCharacter)
    }
  }

  #[allow(
    clippy::single_call_fn,
    reason = "the number callback converts a parse failure with `?`, which needs a function body"
  )]
  fn parse_number(input: &str) -> Result<u32, LexingError> {
    let num = input.parse::<u32>()?;
    if num.is_multiple_of(2) {
      Ok(num)
    } else {
      Err(LexingError::NumberNotEven(num))
    }
  }

  #[derive(Logos, Debug, Clone, Copy, PartialEq)]
  #[logos(error(LexingError, LexingError::unrecognised_character))]
  enum Token<'a> {
    #[regex(r"[0-9]+", |lex| parse_number(lex.slice()))]
    Number(u32),
    #[regex(r"[a-zA-Z_]+")]
    Identifier(&'a str),
  }

  #[test]
  fn test() -> LexTest<'static, Token<'static>> {
    ensure_lex("123abc1234xyz1111111111111111111111111111111111111111111111111111111,", &[
      (Err(LexingError::NumberNotEven(123)), "123", 0..3),
      (Ok(Token::Identifier("abc")), "abc", 3..6),
      (Ok(Token::Number(1234)), "1234", 6..10),
      (Ok(Token::Identifier("xyz")), "xyz", 10..13),
      (
        Err(LexingError::NumberTooLong),
        "1111111111111111111111111111111111111111111111111111111",
        13..68,
      ),
      (Err(LexingError::UnrecognisedCharacter(',')), ",", 68..69),
    ])
    .map(drop)
  }

  #[derive(Logos, Debug, PartialEq)]
  #[logos(extras = Vec<&'static str>)]
  #[logos(error(&'static str, callback = |lex| { lex.extras_mut().push("a"); "a" }))]
  enum TokenA {
    #[token("absent from the input")]
    Unmatched,
  }

  #[derive(Logos, Debug, PartialEq)]
  #[logos(extras = Vec<&'static str>)]
  #[logos(error(&'static str, callback = callback_b))]
  enum TokenB {
    #[token("absent from the input")]
    Unmatched,
  }

  #[allow(
    clippy::single_call_fn,
    reason = "the error callback of `TokenB` is named by path, where `TokenA` uses a closure"
  )]
  fn callback_b(lexer: &mut Lexer<'_, TokenB>) -> &'static str {
    lexer.extras_mut().push("b");
    "b"
  }

  /// The error of every token of the first lexer, the same for the second, and the extras both
  /// callbacks recorded into.
  type CallbackRuns = (Vec<Option<&'static str>>, Vec<Option<&'static str>>, Vec<&'static str>);

  #[test]
  fn error_callback_test() -> Compared<CallbackRuns> {
    let mut lexer_a = Lexer::<TokenA>::new("aaaaaaaaaaaaaaa");
    let errors_a = lexer_a.by_ref().map(Result::err).collect();

    let mut lexer_b = Lexer::<TokenB>::with_extras("bbbbbbbbbb", lexer_a.into_extras());
    let errors_b = lexer_b.by_ref().map(Result::err).collect();

    ensure_observed(
      (errors_a, errors_b, lexer_b.into_extras()),
      (vec![Some("a"); 15], vec![Some("b"); 10], [vec!["a"; 15], vec!["b"; 10]].concat()),
      "each lexer reports every byte through its own callback, which records into the shared extras",
    )
    .map(drop)
  }
}
