//! `Lexer::bump` extends the current token, or refuses and leaves the lexer as it was.

#[cfg(test)]
mod tests {
  use logos::BumpError;
  use logos::Logos;
  use logos::Span;
  use tests::Compared;
  use tests::ensure_observed;

  #[derive(Logos, Debug, PartialEq)]
  enum Token {
    #[token("<")]
    Open,
  }

  #[derive(Logos, Debug, PartialEq)]
  #[logos(utf8 = false)]
  enum ByteToken {
    #[token("<")]
    Open,
  }

  /// The result of a bump, then the slice, the span and the remainder of the lexer.
  type Bumped<Slice> = (Result<(), BumpError>, Slice, Span, Slice);

  /// A token as the lexer returns it from `next`, with its span.
  type Lexed = (Option<Result<Token, ()>>, Span);

  /// The result of a bump after the first token, then the first, the second and the last token.
  type Continued = (Result<(), BumpError>, [Lexed; 3]);

  /// Lex the `<` of "<é>", then bump by `length` bytes.
  fn bumped(length: usize) -> Bumped<&'static str> {
    let mut lexer = Token::lexer("<\u{e9}>");
    let _open: Option<Result<Token, ()>> = lexer.next();

    (lexer.bump(length), lexer.slice(), lexer.span(), lexer.remainder())
  }

  #[test]
  fn bump_extends_the_token_to_a_boundary() -> Compared<Bumped<&'static str>> {
    ensure_observed(
      bumped(2),
      (Ok(()), "<\u{e9}", 0..3, ">"),
      "two more bytes take in the whole two-byte character",
    )
    .map(drop)
  }

  #[test]
  fn bump_by_nothing_changes_nothing() -> Compared<Bumped<&'static str>> {
    ensure_observed(
      bumped(0),
      (Ok(()), "<", 0..1, "\u{e9}>"),
      "a bump by zero bytes succeeds and keeps the token",
    )
    .map(drop)
  }

  #[test]
  fn bump_reaches_the_end_of_the_source() -> Compared<Bumped<&'static str>> {
    ensure_observed(
      bumped(3),
      (Ok(()), "<\u{e9}>", 0..4, ""),
      "the token may grow to the end of the source, which leaves no remainder",
    )
    .map(drop)
  }

  #[test]
  fn bump_into_a_character_is_refused() -> Compared<Bumped<&'static str>> {
    ensure_observed(
      bumped(1),
      (
        Err(BumpError::Boundary {
          offset: 2
        }),
        "<",
        0..1,
        "\u{e9}>",
      ),
      "an end inside a character is refused with its offset, and the lexer is unchanged",
    )
    .map(drop)
  }

  #[test]
  fn bump_past_the_end_is_refused() -> Compared<Bumped<&'static str>> {
    ensure_observed(
      bumped(4),
      (
        Err(BumpError::Boundary {
          offset: 5
        }),
        "<",
        0..1,
        "\u{e9}>",
      ),
      "an end past the source is refused with its offset, and the lexer is unchanged",
    )
    .map(drop)
  }

  #[test]
  fn bump_that_overflows_is_refused() -> Compared<Bumped<&'static str>> {
    ensure_observed(
      bumped(usize::MAX),
      (
        Err(BumpError::Overflow {
          end:    1,
          length: usize::MAX,
        }),
        "<",
        0..1,
        "\u{e9}>",
      ),
      "a length that overflows the offset is refused with both numbers, and the lexer is unchanged",
    )
    .map(drop)
  }

  #[test]
  fn bump_in_a_byte_source_may_split_a_character() -> Compared<Bumped<&'static [u8]>> {
    let mut lexer = ByteToken::lexer(b"<\xC3\xA9>");
    let _open: Option<Result<ByteToken, ()>> = lexer.next();

    ensure_observed(
      (lexer.bump(1), lexer.slice(), lexer.span(), lexer.remainder()),
      (Ok(()), b"<\xC3".as_slice(), 0..2, b"\xA9>".as_slice()),
      "every offset inside a byte source is a boundary",
    )
    .map(drop)
  }

  #[test]
  fn lexing_continues_after_the_bumped_token() -> Compared<Continued> {
    let mut lexer = Token::lexer("<\u{e9}<");
    let open = (lexer.next(), lexer.span());
    let bumped = lexer.bump(2);
    let after = (lexer.next(), lexer.span());
    let end = (lexer.next(), lexer.span());

    ensure_observed(
      (bumped, [open, after, end]),
      (Ok(()), [(Some(Ok(Token::Open)), 0..1), (Some(Ok(Token::Open)), 3..4), (None, 4..4)]),
      "the next token starts where the bumped token ends",
    )
    .map(drop)
  }

  #[test]
  fn bump_errors_name_the_refused_offsets() -> Compared<[String; 2]> {
    ensure_observed(
      [
        BumpError::Boundary {
          offset: 2
        }
        .to_string(),
        BumpError::Overflow {
          end: 1, length: 7
        }
        .to_string(),
      ],
      [
        "byte 2 is past the end of the source or not on a boundary".to_owned(),
        "extending the token that ends at byte 1 by 7 bytes overflows".to_owned(),
      ],
      "each error says which offset it refused",
    )
    .map(drop)
  }
}
