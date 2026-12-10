//! The derive finds the `logos` crate through the path given by `#[logos(crate = ...)]`.

#[cfg(test)]
mod tests {
  use logos::Logos;
  use tests::LexTest;
  use tests::ensure_lex;

  mod some {
    pub(super) mod path {
      pub(in super::super) use logos as _logos;
    }
  }

  #[derive(Logos, Debug, Clone, Copy, PartialEq)]
  #[logos(crate = some::path::_logos)]
  #[logos(skip r"[ \t\n\f]+")]
  enum Token {
    #[regex("-?[0-9]+")]
    LiteralInteger,

    #[token("'")]
    SingleQuote,
  }

  #[test]
  fn simple() -> LexTest<'static, Token> {
    ensure_lex("' -1'2  '", &[
      (Ok(Token::SingleQuote), "'", 0..1),
      (Ok(Token::LiteralInteger), "-1", 2..4),
      (Ok(Token::SingleQuote), "'", 4..5),
      (Ok(Token::LiteralInteger), "2", 5..6),
      (Ok(Token::SingleQuote), "'", 8..9),
    ])
    .map(drop)
  }
}
