//! A lexer morphs into a lexer of another token type and keeps its place in the source.

#[cfg(test)]
mod tests {
  use logos::Lexer;
  use logos::Logos;
  use logos::Span;
  use tests::Compared;
  use tests::ensure_observed;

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

  /// The opening quote, the tokens inside the string, and what follows the closing quote.
  type StringRun = (Option<Result<Outer, ()>>, Vec<Result<Inner, ()>>, Option<Result<Outer, ()>>);

  #[test]
  fn main() -> Compared<StringRun> {
    let mut outer = Outer::lexer(r#""Hello W\u{00f4}rld\n""#);

    // The outer lexer has picked up the initial quote character
    let start = outer.next();

    // We've entered a string, parser creates sublexer
    let mut inner = outer.morph::<Inner>();
    let string = inner.by_ref().take(5).collect();

    // We've exited the string, parser returns to outer lexer
    outer = inner.morph();

    ensure_observed(
      (start, string, outer.next()),
      (
        Some(Ok(Outer::StartString)),
        vec![
          Ok(Inner::Text),
          Ok(Inner::EscapedCodepoint),
          Ok(Inner::Text),
          Ok(Inner::EscapedNewline),
          Ok(Inner::EndString),
        ],
        None,
      ),
      "each lexer continues where the other one stopped",
    )
    .map(drop)
  }

  enum Modes<'source> {
    Outer(Lexer<'source, Outer>),
    Inner(Lexer<'source, Inner>),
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
  impl Iterator for ModeBridge<'_> {
    type Item = Result<Tokens, ()>;

    fn next(&mut self) -> Option<Self::Item> {
      let (lexed, switched) = match self.mode {
        Modes::Inner(ref mut inner) => {
          let result = inner.next();
          let switched = (result == Some(Ok(Inner::EndString))).then(|| Modes::Outer(inner.clone().morph()));
          (result.map(|lexed| lexed.map(Tokens::InnerToken)), switched)
        }
        Modes::Outer(ref mut outer) => {
          let result = outer.next();
          let switched = (result == Some(Ok(Outer::StartString))).then(|| Modes::Inner(outer.clone().morph()));
          (result.map(|lexed| lexed.map(Tokens::OuterToken)), switched)
        }
      };
      if let Some(mode) = switched {
        self.mode = mode;
      }
      lexed
    }
  }

  #[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
  struct CountA(usize);

  #[derive(Copy, Clone, Debug, Eq, PartialEq, Logos)]
  #[logos(extras = CountA, skip " ")]
  enum First {
    #[token("a", |lex| lex.extras_mut().0 = lex.extras().0.saturating_add(1))]
    LetterA,
    #[token("b")]
    LetterB,
  }

  #[derive(Copy, Clone, Debug, Eq, PartialEq, Logos)]
  #[logos(extras = String)]
  enum Second {
    #[token("b")]
    LetterB,
    #[token(".")]
    Dot,
    #[token("...")]
    Ellipsis,
  }

  /// Token before the mode switch, retained span and extras, and next token.
  type Transition<Token, Extras> = (Option<Result<First, ()>>, Span, Extras, Option<Result<Token, ()>>);

  #[test]
  fn morph_with_extras_replaces_extras_and_keeps_span() -> Compared<Transition<Second, String>> {
    let mut first = First::lexer(" ab");
    let before = first.next();
    let mut second = first.morph_with_extras::<Second>(String::from("hello"));
    let span = second.span();
    let after = second.next();

    ensure_observed(
      (before, span, second.into_extras(), after),
      (Some(Ok(First::LetterA)), 1..2, String::from("hello"), Some(Ok(Second::LetterB))),
      "replacement extras and cursor across a mode switch",
    )
    .map(drop)
  }

  #[test]
  fn morph_map_extras_carries_state() -> Compared<Transition<Second, String>> {
    let mut first = First::lexer_with_extras(" ab", CountA(1));
    let before = first.next();
    let prefix = String::from("saw ");
    let mut second = first.morph_map_extras::<Second, _>(|count| {
      let mut seen = prefix;
      seen.push_str(&count.0.to_string());
      seen
    });
    let span = second.span();
    let after = second.next();

    ensure_observed(
      (before, span, second.into_extras(), after),
      (Some(Ok(First::LetterA)), 1..2, String::from("saw 2"), Some(Ok(Second::LetterB))),
      "mapping consumes its capture and carries the old extras forward",
    )
    .map(drop)
  }

  #[test]
  fn morph_default_extras_resets_extras() -> Compared<Transition<First, CountA>> {
    let mut first = First::lexer_with_extras(" ab", CountA(1));
    let before = first.next();
    let mut reset = first.morph_default_extras::<First>();

    ensure_observed(
      (before, reset.span(), *reset.extras(), reset.next()),
      (Some(Ok(First::LetterA)), 1..2, CountA::default(), Some(Ok(First::LetterB))),
      "default extras and cursor across a mode switch",
    )
    .map(drop)
  }

  #[test]
  fn morph_preserves_partial_input_mode() -> Compared<[Transition<Second, Span>; 2]> {
    let mut partial_first = Lexer::<First>::new_partial(" a.");
    let before = partial_first.next();
    let mut partial = partial_first.morph_default_extras::<Second>();
    let retained = partial.span();
    let after = partial.next();

    let mut full_first = First::lexer(" a.");
    let before_full = full_first.next();
    let mut full = full_first.morph_default_extras::<Second>();
    let retained_full = full.span();
    let after_full = full.next();

    ensure_observed(
      [
        (before, retained, partial.span(), after),
        (before_full, retained_full, full.span(), after_full),
      ],
      [
        (Some(Ok(First::LetterA)), 1..2, 2..2, None),
        (Some(Ok(First::LetterA)), 1..2, 2..3, Some(Ok(Second::Dot))),
      ],
      "partial input retains the previous span and waits for a complete token, where the same suffix is a complete token of full input",
    )
    .map(drop)
  }

  #[test]
  fn iterating_modes() -> Compared<Vec<Result<Tokens, ()>>> {
    let moded = ModeBridge {
      mode: Modes::Outer(Outer::lexer(r#""Hello W\u{00f4}\162ld\n""#)),
    };

    ensure_observed(
      moded.collect(),
      vec![
        Ok(Tokens::OuterToken(Outer::StartString)),
        Ok(Tokens::InnerToken(Inner::Text)),
        Ok(Tokens::InnerToken(Inner::EscapedCodepoint)),
        Ok(Tokens::InnerToken(Inner::EscapedOctal)),
        Ok(Tokens::InnerToken(Inner::Text)),
        Ok(Tokens::InnerToken(Inner::EscapedNewline)),
        Ok(Tokens::InnerToken(Inner::EndString)),
      ],
      "an iterator that switches lexers at the quotes yields the tokens of both in source order",
    )
    .map(drop)
  }
}
