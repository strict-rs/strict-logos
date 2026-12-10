//! A `.` in a text pattern matches one whole character, in text sources and in byte sources.

#[cfg(test)]
mod tests {
  use logos::Logos;
  use tests::Compared;
  use tests::ensure_observed;

  #[derive(Logos, Debug, PartialEq)]
  enum TestUnicodeDot {
    #[regex(".")]
    Dot,
  }

  #[derive(Logos, Debug, PartialEq)]
  #[logos(utf8 = false)]
  enum TestUnicodeDotBytes {
    #[regex(".", priority = 100)]
    Dot,
    #[regex(b".", priority = 0)]
    InvalidUtf8,
  }

  /// The first token, the input left after it, and the token after that.
  type DotRun<Token, Rest> = (Option<Result<Token, ()>>, Rest, Option<Result<Token, ()>>);

  #[test]
  fn test_unicode_dot_str_ascii() -> Compared<DotRun<TestUnicodeDot, &'static str>> {
    let mut lexer = TestUnicodeDot::lexer("a");

    ensure_observed(
      (lexer.next(), lexer.remainder(), lexer.next()),
      (Some(Ok(TestUnicodeDot::Dot)), "", None),
      "one ASCII character is one dot",
    )
    .map(drop)
  }

  #[test]
  fn test_unicode_dot_str_unicode() -> Compared<DotRun<TestUnicodeDot, &'static str>> {
    let mut lexer = TestUnicodeDot::lexer("\u{e853}");

    ensure_observed(
      (lexer.next(), lexer.remainder(), lexer.next()),
      (Some(Ok(TestUnicodeDot::Dot)), "", None),
      "one three-byte character is one dot",
    )
    .map(drop)
  }

  #[test]
  fn test_unicode_dot_bytes_ascii() -> Compared<DotRun<TestUnicodeDotBytes, &'static [u8]>> {
    let mut lexer = TestUnicodeDotBytes::lexer(b"a");

    ensure_observed(
      (lexer.next(), lexer.remainder(), lexer.next()),
      (Some(Ok(TestUnicodeDotBytes::Dot)), b"".as_slice(), None),
      "one ASCII byte is one dot",
    )
    .map(drop)
  }

  #[test]
  fn test_unicode_dot_bytes_unicode() -> Compared<DotRun<TestUnicodeDotBytes, &'static [u8]>> {
    let mut lexer = TestUnicodeDotBytes::lexer("\u{e853}".as_bytes());

    ensure_observed(
      (lexer.next(), lexer.remainder(), lexer.next()),
      (Some(Ok(TestUnicodeDotBytes::Dot)), b"".as_slice(), None),
      "the three bytes of one character are one dot",
    )
    .map(drop)
  }

  #[test]
  fn test_unicode_dot_bytes_invalid_utf8() -> Compared<DotRun<TestUnicodeDotBytes, &'static [u8]>> {
    let mut lexer = TestUnicodeDotBytes::lexer(b"\xff");

    ensure_observed(
      (lexer.next(), lexer.remainder(), lexer.next()),
      (Some(Ok(TestUnicodeDotBytes::InvalidUtf8)), b"".as_slice(), None),
      "a byte that is not text falls through to the byte pattern",
    )
    .map(drop)
  }
}
