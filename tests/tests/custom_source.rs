//! A lexer over a custom `Source` reports a token end that the source refuses as one last error.

#[cfg(test)]
mod tests {
  use std::ops::Range;

  use logos::Lexer;
  use logos::Logos;
  use logos::Source;
  use logos::Span;
  use logos::internal::LexerInternal as _;
  use logos::source::Chunk;
  use tests::Compared;
  use tests::ensure_observed;

  /// Text that can only be split at even offsets.
  #[derive(Debug)]
  struct EvenSplits(&'static str);

  impl Source for EvenSplits {
    type Slice<'a> = &'a str;

    fn len(&self) -> usize {
      self.0.len()
    }

    fn read<'a, Bytes>(&'a self, offset: usize) -> Option<Bytes>
    where
      Bytes: Chunk<'a>,
    {
      self.0.read(offset)
    }

    fn slice(&self, range: Range<usize>) -> Option<&str> {
      self.0.get(range)
    }

    fn as_slice(&self) -> &str {
      self.0
    }

    fn split_slice<'a>(slice: &'a str, at: usize) -> Option<(&'a str, &'a str)>
    where
      Self: 'a,
    {
      slice.split_at_checked(at).filter(|_| at.is_multiple_of(2))
    }

    fn is_boundary(&self, index: usize) -> bool {
      self.0.is_char_boundary(index)
    }
  }

  /// A run of ASCII letters, lexed without the derive because the source is not text or bytes.
  #[derive(Debug, PartialEq)]
  struct Word;

  impl<'source> Logos<'source> for Word {
    type Error = ();
    type Extras = ();
    type Source = EvenSplits;

    fn lex(lexer: &mut Lexer<'source, Self>) -> Option<Result<Self, ()>> {
      let start = lexer.offset();
      let mut end = start;
      while lexer.read::<u8>(end).is_some_and(|byte| byte.is_ascii_alphabetic()) {
        end = end.saturating_add(1);
      }
      if end > start {
        lexer.end(end);
        return Some(lexer.commit().then_some(Self).ok_or(()));
      }

      // Any other character is an error, and the end of the input ends the tokens.
      let _other: u8 = lexer.read(start)?;
      lexer.end_to_boundary(start.saturating_add(1));
      let _committed: bool = lexer.commit();
      Some(Err(()))
    }
  }

  /// A token with its slice and span, the input left after it, and the token after that.
  type Run = (Option<Result<Word, ()>>, &'static str, Span, &'static str, Option<Result<Word, ()>>);

  /// Lex the first two tokens of `source`.
  fn run(source: &'static EvenSplits) -> Run {
    let mut lexer = Word::lexer(source);

    (lexer.next(), lexer.slice(), lexer.span(), lexer.remainder(), lexer.next())
  }

  #[test]
  fn a_token_end_the_source_accepts_is_lexed() -> Compared<Run> {
    static SOURCE: EvenSplits = EvenSplits("ab cd");

    ensure_observed(
      run(&SOURCE),
      (Some(Ok(Word)), "ab", 0..2, " cd", Some(Err(()))),
      "a word that ends at an even offset is a token, and lexing goes on after it",
    )
    .map(drop)
  }

  #[test]
  fn a_token_end_the_source_refuses_ends_lexing_with_one_error() -> Compared<Run> {
    static SOURCE: EvenSplits = EvenSplits("abc de");

    ensure_observed(
      run(&SOURCE),
      (Some(Err(())), "abc de", 0..6, "", None),
      "a word that ends at an odd offset turns the rest of the input into one error, after which the input is at its end",
    )
    .map(drop)
  }
}
