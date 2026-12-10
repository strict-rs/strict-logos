//! Token and skip callbacks of every supported shape produce values, errors and side effects.

#[cfg(test)]
mod tests {
  use std::num::ParseFloatError;
  use std::num::ParseIntError;

  #[derive(Default, Debug, Clone, PartialEq)]
  enum LexingError {
    ParseNumberError,
    #[default]
    Other,
  }

  impl From<ParseIntError> for LexingError {
    fn from(_: ParseIntError) -> Self {
      Self::ParseNumberError
    }
  }

  impl From<ParseFloatError> for LexingError {
    fn from(_: ParseFloatError) -> Self {
      Self::ParseNumberError
    }
  }

  mod data {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    use super::LexingError;

    #[derive(Logos, Debug, PartialEq)]
    #[logos(error = LexingError)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token<'a> {
      #[regex(r"[a-zA-Z]+", |lex| lex.slice())]
      Text(&'a str),

      #[regex(r"-?[0-9]+", |lex| lex.slice().parse())]
      Integer(i64),

      #[regex(r"-?[0-9]+\.[0-9]+", |lex| lex.slice().parse())]
      Float(f64),
    }

    /// A token as the lexer returns it from `next`.
    type Lexed = Option<Result<Token<'static>, LexingError>>;

    /// A failed token with its slice, the token after it with its slice, and the end of the input.
    type Recovery = (Lexed, &'static str, Lexed, &'static str, Lexed);

    #[test]
    fn numeric_callbacks_emit_typed_values() -> Compared<Vec<Result<Token<'static>, LexingError>>> {
      ensure_observed(
        Token::lexer("Hello 1 42 -100 pi 2.5 -77.75").collect(),
        vec![
          Ok(Token::Text("Hello")),
          Ok(Token::Integer(1)),
          Ok(Token::Integer(42)),
          Ok(Token::Integer(-100)),
          Ok(Token::Text("pi")),
          Ok(Token::Float(2.5)),
          Ok(Token::Float(-77.75)),
        ],
        "each callback fills its variant with the parsed slice",
      )
      .map(drop)
    }

    #[test]
    fn numeric_callback_errors_map_and_lexing_recovers() -> Compared<Recovery> {
      let mut lexer = Token::lexer("9223372036854775808 tail");

      ensure_observed(
        (lexer.next(), lexer.slice(), lexer.next(), lexer.slice(), lexer.next()),
        (
          Some(Err(LexingError::ParseNumberError)),
          "9223372036854775808",
          Some(Ok(Token::Text("tail"))),
          "tail",
          None,
        ),
        "an integer that overflows becomes the mapped error over its slice, and the next token still lexes",
      )
      .map(drop)
    }
  }

  mod nested_lifetime {
    use std::borrow::Cow;

    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    use super::LexingError;

    #[derive(Logos, Debug, PartialEq)]
    #[logos(error = LexingError)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token<'a> {
      #[regex(r"[0-9]+", |lex| {
            let slice = lex.slice();

            slice.parse::<u64>().map(|n| {
                (slice, n)
            })
        })]
      Integer((&'a str, u64)),

      #[regex(r"[a-z]+", |lex| Cow::Borrowed(lex.slice()))]
      Text(Cow<'a, str>),
    }

    #[test]
    fn supplement_lifetime_in_types() -> Compared<Vec<Result<Token<'static>, LexingError>>> {
      ensure_observed(
        Token::lexer("123 hello 42").collect(),
        vec![
          Ok(Token::Integer(("123", 123))),
          Ok(Token::Text(Cow::Borrowed("hello"))),
          Ok(Token::Integer(("42", 42))),
        ],
        "callbacks return values that borrow from the source inside tuples and `Cow`",
      )
      .map(drop)
    }
  }

  mod rust {
    use logos::Lexer;
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    use super::LexingError;

    // Adaptation of implementation by matklad:
    // https://github.com/matklad/fall/blob/527ab331f82b8394949041bab668742868c0c282/lang/rust/syntax/src/rust.fall#L1294-L1324
    #[allow(
      clippy::single_call_fn,
      reason = "finding the end of a raw string takes several statements, which a named callback holds better than the attribute"
    )]
    fn parse_raw_string(lexer: &mut Lexer<'_, Token>) -> bool {
      // Who needs more than 25 hashes anyway? :)
      let q_hashes = concat!('"', "######", "######", "######", "######", "######");
      // skip initial 'r'
      let Some(closing) = q_hashes.get(..lexer.slice().len().saturating_sub(1)) else {
        return false;
      };

      lexer
        .remainder()
        .find(closing)
        .is_some_and(|start| lexer.bump(start.saturating_add(closing.len())).is_ok())
    }

    #[derive(Logos, Debug, Clone, Copy, PartialEq)]
    #[logos(error = LexingError)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token {
      #[regex("[a-zA-Z_][a-zA-Z0-9_]*")]
      Ident,

      #[regex("r#*\"", parse_raw_string)]
      RawString,
    }

    #[test]
    fn raw_strings() -> LexTest<'static, Token> {
      ensure_lex(" r\"foo\" r#\"bar\"# r#####\"baz\"##### r###\"error\"## ", &[
        (Ok(Token::RawString), "r\"foo\"", 1..7),
        (Ok(Token::RawString), "r#\"bar\"#", 8..16),
        (Ok(Token::RawString), "r#####\"baz\"#####", 17..33),
        (Err(LexingError::Other), "r###\"", 34..39),
        (Ok(Token::Ident), "error", 39..44),
        (Err(LexingError::Other), "\"", 44..45),
        (Err(LexingError::Other), "#", 45..46),
        (Err(LexingError::Other), "#", 46..47),
      ])
      .map(drop)
    }
  }

  mod any_token_callback {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    // Adaption of data test for (_) -> Token callbacks
    #[derive(Logos, Debug, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token {
      #[regex(r"[a-zA-Z]+", |_| Token::Text)]
      #[regex(r"-?[0-9]+", |_| Token::Integer)]
      #[regex(r"-?[0-9]+\.[0-9]+", |_| Token::Float)]
      Text,
      Integer,
      Float,
    }

    #[test]
    fn any_token_callback() -> Compared<Vec<Result<Token, ()>>> {
      ensure_observed(
        Token::lexer("Hello 1 42 -100 pi 3.14 -77.77").collect(),
        vec![
          Ok(Token::Text),
          Ok(Token::Integer),
          Ok(Token::Integer),
          Ok(Token::Integer),
          Ok(Token::Text),
          Ok(Token::Float),
          Ok(Token::Float),
        ],
        "a callback on one variant may return any variant of the enum",
      )
      .map(drop)
    }
  }

  mod return_result_skip {
    use logos::BumpError;
    use logos::Lexer;
    use logos::Logos;
    use logos::Skip;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Debug, Default, PartialEq, Clone)]
    enum LexerError {
      UnterminatedComment,
      Bump(BumpError),
      #[default]
      Other,
    }

    #[derive(Logos, Debug, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    #[logos(error = LexerError)]
    enum Token<'src> {
      #[regex(r"<[a-zA-Z0-9-]+>", |lex| lex.slice().trim_matches(['<', '>']))]
      Tag(&'src str),

      #[token("<!--", skip_comment)]
      Comment,
    }

    /// A token as the lexer returns it from `next`.
    type Lexed = Option<Result<Token<'static>, LexerError>>;

    /// The tokens around a closed comment, then the tokens up to an unterminated one.
    type CommentRuns = ([Lexed; 3], [Lexed; 2]);

    #[allow(
      clippy::single_call_fn,
      reason = "the comment token's callback fails with its own error, which needs `?` and so a function body"
    )]
    fn skip_comment<'src>(lexer: &mut Lexer<'src, Token<'src>>) -> Result<Skip, LexerError> {
      let end = lexer.remainder().find("-->").ok_or(LexerError::UnterminatedComment)?;
      lexer.bump(end.saturating_add(3)).map_err(LexerError::Bump)?;

      Ok(Skip)
    }

    #[test]
    fn return_result_skip() -> Compared<CommentRuns> {
      let mut closed = Token::lexer("<foo> <!-- comment --> <bar>");
      let mut unterminated = Token::lexer("<foo> <!-- unterminated comment");

      ensure_observed(
        ([closed.next(), closed.next(), closed.next()], [
          unterminated.next(),
          unterminated.next(),
        ]),
        ([Some(Ok(Token::Tag("foo"))), Some(Ok(Token::Tag("bar"))), None], [
          Some(Ok(Token::Tag("foo"))),
          Some(Err(LexerError::UnterminatedComment)),
        ]),
        "a token callback skips a closed comment and returns its error for an unterminated one",
      )
      .map(drop)
    }
  }

  mod skip_callback_function {
    use logos::Lexer;
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, Debug, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    #[logos(skip("<!--", skip_comment))]
    enum Token<'src> {
      #[regex(r"<[a-zA-Z0-9-]+>", |lex| lex.slice().trim_matches(['<', '>']))]
      Tag(&'src str),
    }

    /// A token as the lexer returns it from `next`.
    type Lexed = Option<Result<Token<'static>, ()>>;

    /// The tokens around a closed comment, then the tokens of a source that ends inside a comment.
    type CommentRuns = ([Lexed; 3], [Lexed; 2]);

    #[allow(
      clippy::single_call_fn,
      reason = "the skip pattern of the enum names this callback by path in `#[logos(skip(...))]`"
    )]
    fn skip_comment<'src>(lexer: &mut Lexer<'src, Token<'src>>) -> Result<(), ()> {
      let end = lexer
        .remainder()
        .find("-->")
        .map_or_else(|| lexer.remainder().len(), |start| start.saturating_add(3));
      lexer.bump(end).map_err(drop)
    }

    #[test]
    fn skip_callback_function() -> Compared<CommentRuns> {
      let mut closed = Token::lexer("<foo> <!-- comment --> <bar>");
      let mut unterminated = Token::lexer("<foo> <!-- unterminated comment");

      ensure_observed(
        ([closed.next(), closed.next(), closed.next()], [
          unterminated.next(),
          unterminated.next(),
        ]),
        ([Some(Ok(Token::Tag("foo"))), Some(Ok(Token::Tag("bar"))), None], [
          Some(Ok(Token::Tag("foo"))),
          None,
        ]),
        "a skip callback skips a closed comment, and the rest of the input for an unterminated one",
      )
      .map(drop)
    }
  }

  mod skip_callback_closure {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Debug, Clone, Copy, Default)]
    struct Extras {
      line_num: usize,
    }

    #[derive(Logos, Debug, PartialEq)]
    #[logos(skip r"[ \r]")]
    #[logos(skip(r"\n", callback = |lex| { lex.extras_mut().line_num = lex.extras().line_num.saturating_add(1); }))]
    #[logos(extras = Extras)]
    enum Token {
      #[regex("[a-z]+")]
      Letters,
      #[regex("[0-9]+")]
      Numbers,
    }

    /// Every token that lexed, and the line number of every error.
    type LineRun = (Vec<Token>, Vec<usize>);

    #[test]
    fn skip_callback_closure() -> Compared<LineRun> {
      let mut lexer = Token::lexer(concat!("abc 123\n", "ab( |23\n", "Abc 123\n",));
      let mut tokens = Vec::new();
      let mut error_lines = Vec::new();

      while let Some(token_result) = lexer.next() {
        match token_result {
          Ok(token) => tokens.push(token),
          Err(()) => error_lines.push(lexer.extras().line_num),
        }
      }

      ensure_observed(
        (tokens, error_lines),
        (
          vec![
            Token::Letters,
            Token::Numbers,
            Token::Letters,
            Token::Numbers,
            Token::Letters,
            Token::Numbers,
          ],
          vec![1, 1, 2],
        ),
        "the skip closure counts each line break, so every error knows its line",
      )
      .map(drop)
    }
  }

  mod skip_equal_priorities {
    use logos::Lexer;
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, Debug, PartialEq)]
    // Ignore all other characters (. doesn't match newlines)
    #[logos(skip("(.|\n)", priority = 1))]
    enum Token<'s> {
      #[regex(r"[0-9]+")]
      Numbers(&'s str),
      #[regex(r"[!@#$%^&*]")]
      Op(&'s str),
    }

    #[test]
    fn skip_equal_priorities() -> Compared<Result<Vec<Token<'static>>, ()>> {
      // The second line starts with twelve spaces and holds "😊".
      ensure_observed(
        Lexer::new(
          "123all letters are considered comments456\n            *other characters too& % 789\u{1f60a}! @ 012anything not a number or an \
           op345 678 ^ 901",
        )
        .collect(),
        Ok(vec![
          Token::Numbers("123"),
          Token::Numbers("456"),
          Token::Op("*"),
          Token::Op("&"),
          Token::Op("%"),
          Token::Numbers("789"),
          Token::Op("!"),
          Token::Op("@"),
          Token::Numbers("012"),
          Token::Numbers("345"),
          Token::Numbers("678"),
          Token::Op("^"),
          Token::Numbers("901"),
        ]),
        "a catch-all skip of lower priority leaves the numbers and operators as tokens",
      )
      .map(drop)
    }
  }

  mod skip_all_callback_types {
    use logos::Lexer;
    use logos::Logos;
    use logos::Skip;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos)]
    #[logos(extras = Vec<&'static str>)]
    #[logos(error = &'static str)]
    #[logos(skip "a")]
    #[logos(skip("b", callback = |lex| lex.extras_mut().push("inline_callback")))]
    #[logos(skip("c", labelled_callback))]
    #[logos(skip("d", labelled_skip_callback))]
    #[logos(skip("e|f", labelled_result_callback))]
    #[logos(skip("g|h", labelled_skip_result_callback))]
    enum Token {
      #[token("absent from the input")]
      Unmatched,
    }

    #[allow(
      clippy::single_call_fn,
      reason = "the skip callback under test that returns nothing"
    )]
    fn labelled_callback(lex: &mut Lexer<'_, Token>) {
      lex.extras_mut().push("labelled_callback");
    }

    #[allow(
      clippy::single_call_fn,
      reason = "the skip callback under test that returns `Skip`"
    )]
    fn labelled_skip_callback(lex: &mut Lexer<'_, Token>) -> Skip {
      lex.extras_mut().push("labelled_skip_callback");
      Skip
    }

    #[allow(
      clippy::single_call_fn,
      reason = "the skip callback under test that returns a `Result` of nothing"
    )]
    fn labelled_result_callback(lex: &mut Lexer<'_, Token>) -> Result<(), &'static str> {
      lex.extras_mut().push("labelled_result_callback");

      if lex.slice() == "e" { Ok(()) } else { Err("f") }
    }

    #[allow(
      clippy::single_call_fn,
      reason = "the skip callback under test that returns a `Result` of `Skip`"
    )]
    fn labelled_skip_result_callback(lex: &mut Lexer<'_, Token>) -> Result<Skip, &'static str> {
      lex.extras_mut().push("labelled_skip_result_callback");

      if lex.slice() == "g" { Ok(Skip) } else { Err("h") }
    }

    /// The error of every token, the callbacks in the order they ran, and whether the lexer then
    /// stays at the end of the input.
    type SkipRun = (Vec<Option<&'static str>>, Vec<&'static str>, bool);

    #[test]
    fn skip_callbacks_preserve_side_effect_order_and_propagate_errors() -> Compared<SkipRun> {
      let mut lexer = Lexer::<Token>::new("abcdefghhgfedcba");
      let errors = lexer.by_ref().map(Result::err).collect();
      let callbacks = lexer.extras().clone();

      ensure_observed(
        (errors, callbacks, lexer.next().is_none()),
        (
          vec![Some("f"), Some("h"), Some("h"), Some("f")],
          vec![
            "inline_callback",
            "labelled_callback",
            "labelled_skip_callback",
            "labelled_result_callback",
            "labelled_result_callback",
            "labelled_skip_result_callback",
            "labelled_skip_result_callback",
            "labelled_skip_result_callback",
            "labelled_skip_result_callback",
            "labelled_result_callback",
            "labelled_result_callback",
            "labelled_skip_callback",
            "labelled_callback",
            "inline_callback",
          ],
          true,
        ),
        "every skip callback runs once per match in input order, and only the failing ones produce tokens",
      )
      .map(drop)
    }
  }
}
