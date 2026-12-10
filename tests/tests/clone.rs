//! Cloning a lexer does not clone, free or leak the token it produced last.

#[cfg(test)]
mod tests {
  use std::cell::Cell;

  use logos::Logos;
  use tests::Compared;
  use tests::ensure_observed;

  #[derive(Logos, Clone, Debug, PartialEq)]
  enum Token {
    #[token("a", |_| Evil::default())]
    Evil(Evil),
  }

  /// Counts how often it has been cloned. A clone starts counting from zero.
  #[derive(Debug, Default, PartialEq)]
  struct Evil(Box<Cell<u8>>);

  impl Clone for Evil {
    fn clone(&self) -> Self {
      self.0.set(self.0.get().saturating_add(1));
      Self::default()
    }
  }

  /// A token as the lexer returns it from `next`.
  type Lexed = Option<Result<Token, ()>>;

  /// The clone count of a token when it is produced, after its lexer is cloned, of a clone of the
  /// token, and after that clone was made. Then the next token of the cloned and of the original
  /// lexer.
  type CloneCounts = (Option<u8>, Option<u8>, Option<u8>, Option<u8>, Lexed, Lexed);

  #[test]
  fn test_it_works_without_cloning() -> Compared<Vec<Result<Token, ()>>> {
    ensure_observed(
      Token::lexer("aaa").collect(),
      vec![
        Ok(Token::Evil(Evil::default())),
        Ok(Token::Evil(Evil::default())),
        Ok(Token::Evil(Evil::default())),
      ],
      "every token arrives with a clone count of zero",
    )
    .map(drop)
  }

  #[test]
  fn test_clone_ub() -> Compared<(Lexed, Lexed, Lexed)> {
    let mut lexer = Token::lexer("a");
    let produced = lexer.next();

    // In logos 0.14.1, this causes use-after-free (UB),
    // because `Clone` dereferences the value returned by the last call to `lexer.next()`,
    // which got deallocated.
    // A real-life example where this could happen is with `Rc`.
    // Note that it may still pass `cargo test`, it will fail with Miri.
    let mut cloned = lexer.clone();

    ensure_observed(
      (produced, cloned.next(), lexer.next()),
      (Some(Ok(Token::Evil(Evil::default()))), None, None),
      "a lexer cloned after its last token is at the end of the input, like the original",
    )
    .map(drop)
  }

  #[test]
  fn test_clone_leak() -> Compared<CloneCounts> {
    let mut lexer = Token::lexer("a");
    let evil = lexer.next().and_then(Result::ok).map(|Token::Evil(evil)| evil);
    let count = || evil.as_ref().map(|token| token.0.get());
    let produced = count();

    // In logos 0.14.1, this causes a memory leak because `evil` is cloned with `lexer`.
    // This produces a clone count of 1. It will fail even on `cargo test`.
    let mut cloned = lexer.clone();
    let after_lexer_clone = count();

    let copy = evil.clone();
    ensure_observed(
      (
        produced,
        after_lexer_clone,
        copy.map(|token| token.0.get()),
        count(),
        cloned.next(),
        lexer.next(),
      ),
      (Some(0), Some(0), Some(0), Some(1), None, None),
      "cloning the lexer leaves the token's clone count alone, and cloning the token raises it by one",
    )
    .map(drop)
  }
}
