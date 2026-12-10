//! A callback decodes string literals into owned tokens, which cloned lexers produce independently.

#[cfg(test)]
mod tests {
  use std::str::Chars;

  use logos::Lexer;
  use logos::Logos;
  use tests::Compared;
  use tests::ensure_observed;

  #[derive(Logos, Clone, Debug, PartialEq)]
  #[logos(skip " ")]
  enum Token {
    #[regex(r#""([^"\\]+|\\.)*""#, decode_string_literal)]
    String(String),
  }

  /// A token as the lexer returns it from `next`.
  type Lexed = Option<Result<Token, ()>>;

  /// Two string literals. The second holds an emoji and three kinds of escapes.
  const SOURCE: &str = "\"Hello, world!\" \"foo\u{1f600}bar\\nbaz \\x3F\\u{1234}\"";

  /// The first literal of [`SOURCE`], decoded.
  const HELLO: Option<&str> = Some("Hello, world!");

  /// The second literal of [`SOURCE`], decoded.
  const ESCAPED: Option<&str> = Some("foo\u{1f600}bar\nbaz \x3F\u{1234}");

  /// A failed token with its slice, the token after it with its slice, and the end of the input.
  type Recovery = (Lexed, &'static str, Lexed, &'static str, Lexed);

  /// What a lexer returns for each decoded literal, where `None` stands for the end of the input.
  fn lexed<const COUNT: usize>(literals: [Option<&str>; COUNT]) -> [Lexed; COUNT] {
    literals.map(|literal| literal.map(|text| Ok(Token::String(text.to_owned()))))
  }

  #[test]
  fn decodes_supported_string_escapes_without_cloning() -> Compared<[Lexed; 3]> {
    let mut lexer = Token::lexer(SOURCE);

    ensure_observed(
      [lexer.next(), lexer.next(), lexer.next()],
      lexed([HELLO, ESCAPED, None]),
      "both literals are decoded and the input ends",
    )
    .map(drop)
  }

  #[test]
  fn cloned_lexers_advance_independently_through_decoded_strings() -> Compared<Vec<Lexed>> {
    let mut original = Token::lexer(SOURCE);
    let mut second = original.clone();
    let mut observed = vec![second.next()];
    let mut third = second.clone();
    let mut fourth = third.clone();
    observed.extend([third.next(), fourth.next(), fourth.next()]);
    let mut fifth = original.clone();
    observed.extend([
      fifth.next(),
      fifth.next(),
      original.next(),
      fifth.next(),
      second.next(),
      second.next(),
      third.next(),
      original.next(),
      original.next(),
    ]);

    ensure_observed(
      observed,
      lexed([
        HELLO, ESCAPED, ESCAPED, None, HELLO, ESCAPED, HELLO, None, ESCAPED, None, None, ESCAPED, None,
      ])
      .into(),
      "each clone continues from where its original stood when it was cloned",
    )
    .map(drop)
  }

  #[test]
  fn invalid_escape_returns_default_error_and_recovers_at_next_token() -> Compared<Recovery> {
    let mut lexer = Token::lexer(r#""bad\q" "ok""#);

    ensure_observed(
      (lexer.next(), lexer.slice(), lexer.next(), lexer.slice(), lexer.next()),
      (
        Some(Err(())),
        r#""bad\q""#,
        Some(Ok(Token::String("ok".to_owned()))),
        r#""ok""#,
        None,
      ),
      "a literal with an unsupported escape is an error over the whole literal, and lexing continues after it",
    )
    .map(drop)
  }

  /// The string literal the lexer just matched, without its quotes and with its escapes decoded.
  /// `None` when it holds an escape that is not supported.
  #[allow(
    clippy::single_call_fn,
    reason = "the callback of the only token is named by path in its `#[regex]` attribute"
  )]
  fn decode_string_literal(lexer: &Lexer<'_, Token>) -> Option<String> {
    let mut chars = lexer.slice().strip_prefix('"')?.strip_suffix('"')?.chars();
    let mut decoded = String::new();
    while let Some(next) = chars.next() {
      if next == '\\' {
        decoded.push(decode_escape(&mut chars)?);
      } else {
        decoded.push(next);
      }
    }
    Some(decoded)
  }

  /// The character an escape stands for, read from just after its backslash.
  #[allow(
    clippy::single_call_fn,
    reason = "decoding one escape is a step of its own inside the loop over the characters of a literal"
  )]
  fn decode_escape(chars: &mut Chars<'_>) -> Option<char> {
    match chars.next()? {
      'n' => Some('\n'),
      'r' => Some('\r'),
      't' => Some('\t'),
      '0' => Some('\0'),
      quoted @ ('\'' | '"' | '\\') => Some(quoted),
      'x' => {
        let hex = [chars.next()?, chars.next()?].iter().collect::<String>();
        u8::from_str_radix(&hex, 16).ok().filter(u8::is_ascii).map(char::from)
      }
      'u' => {
        if chars.next() != Some('{') {
          return None;
        }
        let mut hex = String::new();
        for _ in 0..6_u8 {
          match chars.next()? {
            '}' => break,
            digit => hex.push(digit),
          }
        }
        u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
      }
      _ => None,
    }
  }
}
