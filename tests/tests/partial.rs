//! A lexer over partial input waits for more input before it settles on a token.

#[cfg(test)]
mod tests {
  use logos::Lexer;
  use logos::Logos;
  use logos::Span;
  use tests::Compared;
  use tests::ensure_observed;

  #[derive(Logos, Debug, Clone, Copy, PartialEq)]
  enum Token {
    #[regex(r" ", |_| logos::Skip)]
    #[token(".")]
    Accessor,

    #[token("...")]
    Ellipsis,
  }

  /// A token as the lexer returns it from `next`.
  type Lexed = Option<Result<Token, ()>>;

  #[test]
  fn single_dot() -> Compared<(Lexed, Span)> {
    let mut lex = Lexer::<Token>::new_partial(".");

    ensure_observed(
      (lex.next(), lex.span()),
      (None, 0..0),
      "a lone dot could still grow into an ellipsis, so nothing is lexed",
    )
    .map(drop)
  }

  #[test]
  fn single_dot_with_space() -> Compared<(Lexed, Lexed, Span)> {
    let mut lex = Lexer::<Token>::new_partial(". ");

    ensure_observed(
      (lex.next(), lex.next(), lex.span()),
      (Some(Ok(Token::Accessor)), None, 2..2),
      "the space settles the dot as an accessor and is then skipped to the end of the input",
    )
    .map(drop)
  }

  #[test]
  fn three_dots() -> Compared<Lexed> {
    let mut lex = Lexer::<Token>::new_partial("...");

    ensure_observed(lex.next(), Some(Ok(Token::Ellipsis)), "three dots are a complete ellipsis").map(drop)
  }

  /// Every token up to where the lexer stops, the span it stops at, and the input it leaves unread.
  type Stopped = (Vec<Result<Token, ()>>, Span, &'static str);

  /// Lex with `lexer` until it yields no more tokens.
  fn stopped(mut lexer: Lexer<'static, Token>) -> Stopped {
    let tokens = lexer.by_ref().collect();

    (tokens, lexer.span(), lexer.remainder())
  }

  #[test]
  fn partial_input_leaves_an_unfinished_token_unread() -> Compared<[Stopped; 2]> {
    ensure_observed(
      [stopped(Lexer::new_partial(". ..")), stopped(Lexer::new(". .."))],
      [
        (vec![Ok(Token::Accessor)], 2..2, ".."),
        (vec![Ok(Token::Accessor), Ok(Token::Accessor), Ok(Token::Accessor)], 4..4, ""),
      ],
      "two dots that end partial input stay unread until more input arrives, where full input lexes them as accessors",
    )
    .map(drop)
  }
}
