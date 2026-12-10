//! Unicode property classes match text in their scripts.

mod binary;
mod custom_error;

#[cfg(test)]
mod tests {
  use logos::Logos;
  use tests::LexTest;
  use tests::ensure_lex;

  #[derive(Logos, Debug, Clone, Copy, PartialEq)]
  #[logos(skip r"[ \t\n\f]+")]
  enum Token {
    #[regex(r"[a-zA-Z]+")]
    Ascii,

    #[regex(r"\p{Greek}+")]
    Greek,

    #[regex(r"\p{Cyrillic}+")]
    Cyrillic,
  }

  #[test]
  fn greek() -> LexTest<'static, Token> {
    // "λόγος can do unicode"
    ensure_lex("\u{3bb}\u{3cc}\u{3b3}\u{3bf}\u{3c2} can do unicode", &[
      (Ok(Token::Greek), "\u{3bb}\u{3cc}\u{3b3}\u{3bf}\u{3c2}", 0..10),
      (Ok(Token::Ascii), "can", 11..14),
      (Ok(Token::Ascii), "do", 15..17),
      (Ok(Token::Ascii), "unicode", 18..25),
    ])
    .map(drop)
  }

  #[test]
  fn cyrillic() -> LexTest<'static, Token> {
    // "До свидания"
    ensure_lex("\u{414}\u{43e} \u{441}\u{432}\u{438}\u{434}\u{430}\u{43d}\u{438}\u{44f}", &[
      (Ok(Token::Cyrillic), "\u{414}\u{43e}", 0..4),
      (
        Ok(Token::Cyrillic),
        "\u{441}\u{432}\u{438}\u{434}\u{430}\u{43d}\u{438}\u{44f}",
        5..21,
      ),
    ])
    .map(drop)
  }
}
