//! Patterns that overlap, nest loops or collide with names the generated code uses.

#[cfg(test)]
mod tests {
  mod crunch {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, Copy, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token {
      #[token("else")]
      Else,

      #[token("exposed")]
      Exposed,

      #[regex(r#"[^ \t\n\r\f"'!@#$%\^&*()-+=,.<>/?;:\[\]{}\\|`~]+"#)]
      Ident,
    }

    #[test]
    fn crunch() -> LexTest<'static, Token> {
      ensure_lex("exposed_function", &[(Ok(Token::Ident), "exposed_function", 0..16)]).map(drop)
    }
  }

  mod numbers {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, Copy, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    enum NumericLiteral {
      #[regex(r"[0-9][0-9_]*")]
      UnsignedInteger,

      #[regex(r"[0-9][0-9_]*\.[0-9][0-9_]*[TGMKkmupfa]")]
      ScaledDecimal,

      #[regex(r"[0-9][0-9_]*\.[0-9][0-9_]*[eE][+-]?[0-9][0-9_]*")]
      ScientificDecimal,

      #[regex(r"[0-9][0-9_]*[TGMKkmupfa]")]
      ScaledInteger,

      #[regex(r"[0-9][0-9_]*[eE][+-]?[0-9][0-9_]*")]
      ScientificInteger,

      #[regex(r"[0-9][0-9_]*\.[0-9][0-9_]*")]
      Decimal,
    }

    #[test]
    fn overlapping_numeric_forms_select_the_complete_match() -> LexTest<'static, NumericLiteral> {
      ensure_lex("42.42 42 777777K 90e+8 42.42m 77.77e-29", &[
        (Ok(NumericLiteral::Decimal), "42.42", 0..5),
        (Ok(NumericLiteral::UnsignedInteger), "42", 6..8),
        (Ok(NumericLiteral::ScaledInteger), "777777K", 9..16),
        (Ok(NumericLiteral::ScientificInteger), "90e+8", 17..22),
        (Ok(NumericLiteral::ScaledDecimal), "42.42m", 23..29),
        (Ok(NumericLiteral::ScientificDecimal), "77.77e-29", 30..39),
      ])
      .map(drop)
    }

    #[test]
    fn incomplete_decimal_and_exponent_forms_recover_after_valid_prefixes() -> LexTest<'static, NumericLiteral> {
      ensure_lex("42. 90e+", &[
        (Ok(NumericLiteral::UnsignedInteger), "42", 0..2),
        (Err(()), ".", 2..3),
        (Ok(NumericLiteral::UnsignedInteger), "90", 4..6),
        (Err(()), "e", 6..7),
        (Err(()), "+", 7..8),
      ])
      .map(drop)
    }
  }

  mod benches {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Debug, Clone, Copy, PartialEq, Logos)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token {
      #[regex("[a-zA-Z_$][a-zA-Z0-9_$]*")]
      Identifier,

      #[regex(r#""([^"\\]|\\t|\\u|\\n|\\")*""#)]
      String,

      #[token("private")]
      Private,

      #[token("primitive")]
      Primitive,

      #[token("protected")]
      Protected,

      #[token("in")]
      In,

      #[token("instanceof")]
      Instanceof,

      #[token(".")]
      Accessor,

      #[token("...")]
      Ellipsis,

      #[token("(")]
      ParenOpen,

      #[token(")")]
      ParenClose,

      #[token("{")]
      BraceOpen,

      #[token("}")]
      BraceClose,

      #[token("+")]
      OpAddition,

      #[token("++")]
      OpIncrement,

      #[token("=")]
      OpAssign,

      #[token("==")]
      OpEquality,

      #[token("===")]
      OpStrictEquality,

      #[token("=>")]
      FatArrow,
    }

    #[test]
    fn idents() -> LexTest<'static, Token> {
      static IDENTIFIERS: &str = "It was the year when they finally immanentized the Eschaton";

      ensure_lex(IDENTIFIERS, &[
        (Ok(Token::Identifier), "It", 0..2),
        (Ok(Token::Identifier), "was", 3..6),
        (Ok(Token::Identifier), "the", 7..10),
        (Ok(Token::Identifier), "year", 11..15),
        (Ok(Token::Identifier), "when", 16..20),
        (Ok(Token::Identifier), "they", 21..25),
        (Ok(Token::Identifier), "finally", 26..33),
        (Ok(Token::Identifier), "immanentized", 34..46),
        (Ok(Token::Identifier), "the", 47..50),
        (Ok(Token::Identifier), "Eschaton", 51..59),
      ])
      .map(drop)
    }

    #[test]
    fn keywords_and_punctators() -> LexTest<'static, Token> {
      static SOURCE: &str = "foobar(protected primitive private instanceof in) { + ++ = == === => }";

      ensure_lex(SOURCE, &[
        (Ok(Token::Identifier), "foobar", 0..6),
        (Ok(Token::ParenOpen), "(", 6..7),
        (Ok(Token::Protected), "protected", 7..16),
        (Ok(Token::Primitive), "primitive", 17..26),
        (Ok(Token::Private), "private", 27..34),
        (Ok(Token::Instanceof), "instanceof", 35..45),
        (Ok(Token::In), "in", 46..48),
        (Ok(Token::ParenClose), ")", 48..49),
        (Ok(Token::BraceOpen), "{", 50..51),
        (Ok(Token::OpAddition), "+", 52..53),
        (Ok(Token::OpIncrement), "++", 54..56),
        (Ok(Token::OpAssign), "=", 57..58),
        (Ok(Token::OpEquality), "==", 59..61),
        (Ok(Token::OpStrictEquality), "===", 62..65),
        (Ok(Token::FatArrow), "=>", 66..68),
        (Ok(Token::BraceClose), "}", 69..70),
      ])
      .map(drop)
    }

    #[test]
    fn strings() -> LexTest<'static, Token> {
      static STRINGS: &str = r#""tree" "to" "a" "graph" "that can" "more adequately represent" "loops and arbitrary state jumps" "with\"\"\"out" "the\n\n\n\n\n" "expl\"\"\"osive" "nature\"""of trying to build up all possible permutations in a tree.""#;

      ensure_lex(STRINGS, &[
        (Ok(Token::String), r#""tree""#, 0..6),
        (Ok(Token::String), r#""to""#, 7..11),
        (Ok(Token::String), r#""a""#, 12..15),
        (Ok(Token::String), r#""graph""#, 16..23),
        (Ok(Token::String), r#""that can""#, 24..34),
        (Ok(Token::String), r#""more adequately represent""#, 35..62),
        (Ok(Token::String), r#""loops and arbitrary state jumps""#, 63..96),
        (Ok(Token::String), r#""with\"\"\"out""#, 97..112),
        (Ok(Token::String), r#""the\n\n\n\n\n""#, 113..128),
        (Ok(Token::String), r#""expl\"\"\"osive""#, 129..146),
        (Ok(Token::String), r#""nature\"""#, 147..157),
        (
          Ok(Token::String),
          r#""of trying to build up all possible permutations in a tree.""#,
          157..217,
        ),
      ])
      .map(drop)
    }
  }

  mod unicode_whitespace {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, Copy, PartialEq)]
    #[logos(skip r"\p{Whitespace}+")]
    enum Token {
      #[regex("[0-9]+")]
      Number,
    }

    #[test]
    fn abcdef_trivia() -> LexTest<'static, Token> {
      ensure_lex("   12345\u{2029}67890\t  x ", &[
        (Ok(Token::Number), "12345", 3..8),
        (Ok(Token::Number), "67890", 11..16),
        (Err(()), "x", 19..20),
      ])
      .map(drop)
    }
  }

  mod trivia {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, Copy, PartialEq)]
    #[logos(skip "[a-f]+")]
    enum Token {
      #[regex("[0-9]+")]
      Number,
    }

    #[test]
    fn abcdef_trivia() -> LexTest<'static, Token> {
      ensure_lex("abc12345def67890 afx", &[
        (Ok(Token::Number), "12345", 3..8),
        (Ok(Token::Number), "67890", 11..16),
        (Err(()), " ", 16..17),
        (Err(()), "x", 19..20),
      ])
      .map(drop)
    }
  }

  mod maybe {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, Debug, PartialEq)]
    enum Token {
      #[regex("[0-9A-F][0-9A-F]a?")]
      Tok,
    }

    #[test]
    fn maybe_at_the_end() -> Compared<Option<Result<Token, ()>>> {
      let mut lexer = Token::lexer("F0");

      ensure_observed(
        lexer.next(),
        Some(Ok(Token::Tok)),
        "an optional last part may be missing at the end of the input",
      )
      .map(drop)
    }
  }

  mod colors {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token {
      #[token(" ")]
      Whitespace,
      #[regex("red")]
      Red,
      #[regex("green")]
      Green,
      #[regex("blue")]
      Blue,
      #[regex("[a-zA-Z0-9_$]+")]
      NoHighlight,
    }

    #[test]
    fn match_colors() -> LexTest<'static, Token> {
      ensure_lex("red fred redf green fgreen greenf blue bluef fblue", &[
        (Ok(Token::Red), "red", 0..3),
        (Ok(Token::Whitespace), " ", 3..4),
        (Ok(Token::NoHighlight), "fred", 4..8),
        (Ok(Token::Whitespace), " ", 8..9),
        (Ok(Token::NoHighlight), "redf", 9..13),
        (Ok(Token::Whitespace), " ", 13..14),
        (Ok(Token::Green), "green", 14..19),
        (Ok(Token::Whitespace), " ", 19..20),
        (Ok(Token::NoHighlight), "fgreen", 20..26),
        (Ok(Token::Whitespace), " ", 26..27),
        (Ok(Token::NoHighlight), "greenf", 27..33),
        (Ok(Token::Whitespace), " ", 33..34),
        (Ok(Token::Blue), "blue", 34..38),
        (Ok(Token::Whitespace), " ", 38..39),
        (Ok(Token::NoHighlight), "bluef", 39..44),
        (Ok(Token::Whitespace), " ", 44..45),
        (Ok(Token::NoHighlight), "fblue", 45..50),
      ])
      .map(drop)
    }
  }

  mod type_params {
    use std::num::ParseIntError;

    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Debug, Clone, PartialEq, Default)]
    struct LexingError;

    impl From<ParseIntError> for LexingError {
      fn from(_: ParseIntError) -> Self {
        Self
      }
    }

    #[derive(Debug, PartialEq)]
    struct Nested<S>(S);

    #[derive(Logos, Debug, PartialEq)]
    #[logos(
          type S = &str,
          type N = u64,
          error = LexingError,
          skip r"[ \n\t\f]+",
      )]
    enum Token<S, N> {
      #[regex("[a-z]+")]
      Ident(S),

      #[regex("[0-9]+", priority = 10, callback = |lex| lex.slice().parse())]
      Number(N),

      #[regex("nested", |lex| Nested(lex.slice()))]
      Nested(Nested<S>),
    }

    /// A token as the lexer yields it.
    type Lexed = Result<Token<&'static str, u64>, LexingError>;

    #[test]
    fn substitute_type_params() -> Compared<Vec<Lexed>> {
      ensure_observed(
        Token::lexer("foo 42 bar").collect(),
        vec![Ok(Token::Ident("foo")), Ok(Token::Number(42_u64)), Ok(Token::Ident("bar"))],
        "the type parameters stand for the source slice and for the parsed number",
      )
      .map(drop)
    }
  }

  mod priority_disambiguate_1 {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, Debug, PartialEq)]
    #[logos(skip r"[ \n\t\f]+")]
    enum Token {
      #[regex("[abc]+", priority = 3)]
      Abc,

      #[regex("[cde]+")]
      Cde,
    }

    #[test]
    fn priority_abc() -> Compared<Vec<Result<Token, ()>>> {
      ensure_observed(
        Token::lexer("abc ccc cde").collect(),
        vec![Ok(Token::Abc), Ok(Token::Abc), Ok(Token::Cde)],
        "the higher priority of the first pattern claims the word both patterns match",
      )
      .map(drop)
    }
  }

  mod priority_disambiguate_2 {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, Debug, PartialEq)]
    #[logos(skip r"[ \n\t\f]+")]
    enum Token {
      #[regex("[abc]+")]
      Abc,

      #[regex("[cde]+", priority = 3)]
      Cde,
    }

    #[test]
    fn priority_cbd() -> Compared<Vec<Result<Token, ()>>> {
      ensure_observed(
        Token::lexer("abc ccc cde").collect(),
        vec![Ok(Token::Abc), Ok(Token::Cde), Ok(Token::Cde)],
        "the higher priority of the second pattern claims the word both patterns match",
      )
      .map(drop)
    }
  }

  // This is a case where behavior has changed with the new regex engine
  // Also, the behavior used to be incorrect here, as it should be impossible
  // for the pattern to match "ffoof"
  mod loop_in_loop {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token {
      #[regex("f(f*oo)*")]
      Foo,
    }

    #[test]
    fn test_a_loop_in_a_loop() -> LexTest<'static, Token> {
      ensure_lex("foo ffoo ffffooffoooo foooo foofffffoo f ff ffo ffoofo", &[
        (Ok(Token::Foo), "foo", 0..3),
        (Ok(Token::Foo), "ffoo", 4..8),
        (Ok(Token::Foo), "ffffooffoooo", 9..21),
        (Ok(Token::Foo), "foooo", 22..27),
        (Ok(Token::Foo), "foofffffoo", 28..38),
        (Ok(Token::Foo), "f", 39..40),
        (Ok(Token::Foo), "f", 41..42),
        (Ok(Token::Foo), "f", 42..43),
        (Ok(Token::Foo), "f", 44..45),
        (Ok(Token::Foo), "f", 45..46),
        (Err(()), "o", 46..47),
        (Ok(Token::Foo), "ffoo", 48..52),
        (Ok(Token::Foo), "f", 52..53),
        (Err(()), "o", 53..54),
      ])
      .map(drop)
    }
  }

  mod maybe_in_loop {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token {
      #[regex("f(f?oo)*")]
      Foo,
    }

    #[test]
    fn test_maybe_in_a_loop() -> LexTest<'static, Token> {
      ensure_lex("foo ff ffoo foofoo foooofoo foooo", &[
        (Ok(Token::Foo), "foo", 0..3),
        (Ok(Token::Foo), "f", 4..5),
        (Ok(Token::Foo), "f", 5..6),
        (Ok(Token::Foo), "ffoo", 7..11),
        (Ok(Token::Foo), "foofoo", 12..18),
        (Ok(Token::Foo), "foooofoo", 19..27),
        (Ok(Token::Foo), "foooo", 28..33),
      ])
      .map(drop)
    }
  }

  mod unicode_error_split {
    use logos::Logos;
    use logos::Span;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, Debug, PartialEq)]
    enum Letter {
      #[token("a")]
      Lowercase,
    }

    /// A token as the lexer returns it from `next`, with its slice and its span.
    type Lexed = (Option<Result<Letter, ()>>, &'static str, Span);

    #[test]
    fn test() -> Compared<Lexed> {
      // "💩"
      let mut lex = Letter::lexer("\u{1f4a9}");

      ensure_observed(
        (lex.next(), lex.slice(), lex.span()),
        (Some(Err(())), "\u{1f4a9}", 0..4),
        "an error covers the whole character it starts in, and not only its first byte",
      )
      .map(drop)
    }
  }

  mod merging_asymmetric_loops {
    use logos::Logos;

    #[test]
    fn must_compile() {
      #[derive(Logos)]
      enum Token2 {
        #[regex(r#"[!#$%&*+-./<=>?@\\^|~:]+"#)]
        Operator,

        #[regex(r"/([^*]*[*]+[^*/])*([^*]*[*]+|[^*])*", logos::skip, priority = 3)]
        Ignored,
      }

      let _: Token2 = Token2::Ignored;
    }
  }

  mod error_variant {
    use logos::Logos;

    // Having an enum variant called `Error` can cause conflicts with
    // the Logos trait member `Error` if codegen isn't careful
    #[test]
    fn must_compile() {
      #[derive(Logos)]
      enum Token3 {
        #[token("error")]
        Error,
      }

      let _: Token3 = Token3::Error;
    }
  }

  mod naming_collision {
    use logos::Logos;

    #[test]
    fn must_compile() {
      struct Option;
      struct Result;
      struct Lexer;
      struct Logos;

      #[derive(Logos)]
      enum Token4 {
        #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*")]
        Identifier,
      }

      let _: Option = Option;
      let _: Result = Result;
      let _: Lexer = Lexer;
      let _: Logos = Logos;
      let _: Token4 = Token4::Identifier;
    }
  }

  mod implicit_source_lifetime_collision {
    use logos::Logos;

    #[test]
    fn must_compile() {
      #[derive(Logos)]
      #[logos(lifetime = none)]
      enum Token<'s_, 's, 's___, 's__> {
        #[token("a", |_| ((&5, &true, &-2, &())))]
        Tuple((&'s u8, &'s___ bool, &'s__ i8, &'s_ ())),
      }

      let Token::Tuple((..)) = Token::Tuple((&5, &true, &-2, &()));
    }
  }
}
