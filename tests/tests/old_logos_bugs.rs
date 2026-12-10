//! Tests that fail with Logos as of 2025/11/10

#[cfg(test)]
mod tests {
  // https://github.com/maciejhirsz/logos/issues/160
  mod issue_160 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    #[logos(skip r"[ ]+")]
    enum Token160 {
      #[token("else")]
      Else,
      #[token("else if")]
      ElseIf,
      #[regex(r"[a-z]+")]
      Other,
    }

    #[test]
    fn test() -> LexTest<'static, Token160> {
      ensure_lex("else x else if y", &[
        (Ok(Token160::Else), "else", 0..4),
        (Ok(Token160::Other), "x", 5..6),
        (Ok(Token160::ElseIf), "else if", 7..14),
        (Ok(Token160::Other), "y", 15..16),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/173
  mod issue_173 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Debug, Logos, PartialEq, Copy, Clone)]
    enum Token173 {
      #[regex("[0-9]+")]
      #[regex(r"(\d+[.]\d*f)")]
      Literal,

      #[regex("[a-zA-Z_][a-zA-Z_0-9]*")]
      Ident,

      #[token(".", priority = 100)]
      Dot,
    }

    #[test]
    fn test() -> LexTest<'static, Token173> {
      ensure_lex("a.0.0.0.0", &[
        (Ok(Token173::Ident), "a", 0..1),
        (Ok(Token173::Dot), ".", 1..2),
        (Ok(Token173::Literal), "0", 2..3),
        (Ok(Token173::Dot), ".", 3..4),
        (Ok(Token173::Literal), "0", 4..5),
        (Ok(Token173::Dot), ".", 5..6),
        (Ok(Token173::Literal), "0", 6..7),
        (Ok(Token173::Dot), ".", 7..8),
        (Ok(Token173::Literal), "0", 8..9),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/179
  mod issue_179 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token179 {
      #[token("😎")]
      Sunglasses,
      #[token("😁")]
      Grin,
    }

    #[test]
    fn test_x() -> LexTest<'static, Token179> {
      ensure_lex("x", &[(Err(()), "x", 0..1)]).map(drop)
    }

    #[test]
    fn test_smile() -> LexTest<'static, Token179> {
      // "😁"
      ensure_lex("\u{1f601}", &[(Ok(Token179::Grin), "\u{1f601}", 0..4)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/180
  mod issue_180 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    #[logos(skip r"[ \n\t\f]+")]
    enum Token180 {
      #[token("fast")]
      Fast,
      #[token(".")]
      Period,
      #[regex("[a-zA-Z]+")]
      Text,
      #[regex(r"/\*(?:[^*]|\*+[^*/])+\*+/")]
      Comment,
    }

    #[test]
    fn test() -> LexTest<'static, Token180> {
      ensure_lex("Create ridiculously /* comment */ fast Lexers.", &[
        (Ok(Token180::Text), "Create", 0..6),
        (Ok(Token180::Text), "ridiculously", 7..19),
        (Ok(Token180::Comment), "/* comment */", 20..33),
        (Ok(Token180::Fast), "fast", 34..38),
        (Ok(Token180::Text), "Lexers", 39..45),
        (Ok(Token180::Period), ".", 45..46),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/181
  mod issue_181 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token181 {
      #[token("a")]
      LetterA,

      #[token("axb")]
      Axb,

      #[regex("ax[bc]", priority = 5)]
      Word,
    }

    #[test]
    fn test() -> LexTest<'static, Token181> {
      ensure_lex("ax", &[(Ok(Token181::LetterA), "a", 0..1), (Err(()), "x", 1..2)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/185
  mod issue_185 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos)]
    enum _Token185 {
      #[regex(r#"/\*([^\*]*\*+[^\*/])*([^\*]*\*+|[^\*])*\*/"#)] // regex to match block comments
      BlockComment,
    }

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token185 {
      #[regex(r#"/\*([^*]|\**[^*/])*\*+/"#)]
      BlockComment,
    }

    #[test]
    fn test() -> LexTest<'static, Token185> {
      ensure_lex("/**/", &[(Ok(Token185::BlockComment), "/**/", 0..4)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/187
  mod issue_187 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token187 {
      #[regex(r"[A-Z][A-Z]*[A-Z]")]
      Currency,
    }

    #[test]
    fn test() -> LexTest<'static, Token187> {
      ensure_lex("USD", &[(Ok(Token187::Currency), "USD", 0..3)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/190
  mod issue_190 {
    use std::sync::LazyLock;

    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token190 {
      #[regex(r#""([^\\"]|\\.)*""#)]
      QuoteME,
    }

    /// A string literal of 256 * 64 repetitions of sixteen characters.
    static INPUT: LazyLock<String> = LazyLock::new(|| format!("\"{}\"", "1234567890ABCDEF".repeat(16_384)));

    #[test]
    fn test() -> LexTest<'static, Token190> {
      ensure_lex(INPUT.as_str(), &[(Ok(Token190::QuoteME), INPUT.as_str(), 0..INPUT.len())]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/200
  mod issue_200 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    #[logos(skip r" +")]
    enum Token200 {
      #[token("not")]
      Not,
      #[regex("not[ ]+in")]
      NotIn,
    }

    #[test]
    fn test_200() -> LexTest<'static, Token200> {
      ensure_lex("not not", &[(Ok(Token200::Not), "not", 0..3), (Ok(Token200::Not), "not", 4..7)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/201
  mod issue_201 {
    use logos::Lexer;
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    /// Find the end of a lua long bracket pair given the start as the current token of a lexer.
    /// The closing bracket holds as many `=` as the opening one.
    #[allow(
      clippy::single_call_fn,
      reason = "the closing bracket depends on the length of the opening one, which takes a function body to work out"
    )]
    fn parse_brackets(lex: &mut Lexer<'_, LuaBrackets>) -> bool {
      let level = lex.span().len().saturating_sub(2);
      let closing = format!("]{}]", "=".repeat(level));

      lex
        .remainder()
        .find(&closing)
        .is_some_and(|offset| lex.bump(offset.saturating_add(closing.len())).is_ok())
    }

    #[derive(Logos, Debug, Clone, PartialEq, Eq)]
    #[logos(skip " +")]
    enum LuaBrackets {
      #[regex(r"\[=*\[", parse_brackets)]
      Pair,
    }

    #[test]
    fn test() -> LexTest<'static, LuaBrackets> {
      ensure_lex("[[a]] [=[ b ]] ]=] [===[ C ]===]", &[
        (Ok(LuaBrackets::Pair), "[[a]]", 0..5),
        (Ok(LuaBrackets::Pair), "[=[ b ]] ]=]", 6..18),
        (Ok(LuaBrackets::Pair), "[===[ C ]===]", 19..32),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/202
  mod issue_202 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token {
      #[regex(r"[\u{0}-\u{10FFFF}]")]
      AnyChar,
    }

    #[test]
    fn test() -> LexTest<'static, Token> {
      // "Ω"
      ensure_lex("\u{3a9}", &[(Ok(Token::AnyChar), "\u{3a9}", 0..2)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/203
  mod issue_203 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Debug, Clone, PartialEq, Eq, Logos)]
    #[logos(skip " +")]
    enum SyntaxKind {
      #[regex(r"\d(_?\d)*\.\d(_?\d)*([eE][+-]?\d(_?\d)*)?")]
      Float,
    }

    #[test]
    fn test() -> LexTest<'static, SyntaxKind> {
      ensure_lex("1.1e1 2.3e", &[
        (Ok(SyntaxKind::Float), "1.1e1", 0..5),
        (Ok(SyntaxKind::Float), "2.3", 6..9),
        (Err(()), "e", 9..10),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/213
  mod issue_213 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token213 {
      #[token("+")]
      Plus,

      #[token("-")]
      Minus,

      #[token("*")]
      Times,

      #[token("/")]
      Division,

      #[regex(r"[0-9][0-9_]*")]
      #[regex(r"0b[01_]*[01][01_]*")]
      #[regex(r"0o[0-7_]*[0-7][0-7_]*")]
      #[regex(r"0x[0-9a-fA-F_]*[0-9a-fA-F][0-9a-fA-F_]*")]
      Number,
    }

    #[test]
    fn test() -> LexTest<'static, Token213> {
      ensure_lex("12_3 0b0000_1111", &[
        (Ok(Token213::Number), "12_3", 0..4),
        (Ok(Token213::Number), "0b0000_1111", 5..16),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/220
  mod issue_220 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Clone, Debug, PartialEq)]
    enum Token220 {
      #[regex(r"(?m)\(\*([^*]|\*+[^*)])*\*+\)")]
      Comment,
    }

    #[test]
    fn test() -> LexTest<'static, Token220> {
      ensure_lex("(* hello world *)", &[(Ok(Token220::Comment), "(* hello world *)", 0..17)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/227
  mod issue_227 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token227 {
      #[regex("a+b")]
      APlusB,
      #[token("a")]
      LetterA,
    }

    #[test]
    fn test() -> LexTest<'static, Token227> {
      ensure_lex("aaaaaaaaaaaaaaab", &[(Ok(Token227::APlusB), "aaaaaaaaaaaaaaab", 0..16)]).map(drop)?;
      ensure_lex("a", &[(Ok(Token227::LetterA), "a", 0..1)]).map(drop)?;
      ensure_lex("aa", &[(Ok(Token227::LetterA), "a", 0..1), (Ok(Token227::LetterA), "a", 1..2)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/240
  mod issue_240 {
    use logos::Logos;

    #[derive(Logos, Clone, Debug, PartialEq)]
    #[logos(subpattern alphanumeric = "[a-zA-Z0-9_]")]
    enum _Token240_1<'input> {
      #[regex(r#""?[a-zA-Z](?&alphanumeric)*"?"#, |lex| lex.slice())]
      Sale(&'input str),
      #[regex(r#"[a-zA-Z_]+_function : "[a-zA-Z0-9_ !&+\-)(|*'^]+";"#, |lex| lex.slice())]
      Function(&'input str),
      #[regex(r#"comment *: *".*";"#, |lex| lex.slice(), allow_greedy = true)]
      Comment(&'input str),
      #[regex(r#"[a-z_]+_unit : "1[a-zA-Z]+";"#, |lex| lex.slice())]
      Unit(&'input str),
    }

    #[derive(Logos)]
    enum _Token240_2 {
      #[regex(r#"a(?:(?:'|'')[b'[^']])*"#)]
      Problem,
    }
  }

  // https://github.com/maciejhirsz/logos/issues/242
  mod issue_242 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token242 {
      #[regex("\\d*[13579]", |lex| lex.slice().parse().ok()) ]
      OddNumber(i32),
    }

    #[test]
    fn test() -> LexTest<'static, Token242> {
      ensure_lex("41 42 43 44 45", &[
        (Ok(Token242::OddNumber(41)), "41", 0..2),
        (Err(()), "42", 3..5),
        (Ok(Token242::OddNumber(43)), "43", 6..8),
        (Err(()), "44", 9..11),
        (Ok(Token242::OddNumber(45)), "45", 12..14),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/246
  mod issue_246 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token246 {
      #[regex(r#"""".*?""""#)]
      Triple,
    }

    #[test]
    fn test() -> LexTest<'static, Token246> {
      ensure_lex(r#""""abc""""#, &[(Ok(Token246::Triple), r#""""abc""""#, 0..9)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/251
  mod issue_251 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token251<'a> {
      #[regex(".")]
      Char(&'a str),
    }

    #[test]
    fn test() -> LexTest<'static, Token251<'static>> {
      ensure_lex("*", &[(Ok(Token251::Char("*")), "*", 0..1)]).map(drop)?;
      // "😀"
      ensure_lex("\u{1f600}", &[(Ok(Token251::Char("\u{1f600}")), "\u{1f600}", 0..4)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/252
  mod issue_252 {
    use logos::Logos;

    #[derive(Logos)]
    enum _Token252 {
      #[token("xx")]
      Specific,
      #[regex(r"(xx+|y)+")]
      Generic,
    }
  }

  // https://github.com/maciejhirsz/logos/issues/256
  mod issue_256 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    #[logos(skip r"[ \t\n\f]+")]
    enum Token256 {
      #[regex("(0|-?[1-9](_?[0-9])*)", |lex| {
              lex.slice().replace('_', "").parse().ok()
          })]
      IntegerLiteral(i64),
    }

    #[test]
    fn it_works() -> LexTest<'static, Token256> {
      ensure_lex("-5  -51  0  5  51  1_000  1_ ", &[
        (Ok(Token256::IntegerLiteral(-5)), "-5", 0..2),
        (Ok(Token256::IntegerLiteral(-51)), "-51", 4..7),
        (Ok(Token256::IntegerLiteral(0)), "0", 9..10),
        (Ok(Token256::IntegerLiteral(5)), "5", 12..13),
        (Ok(Token256::IntegerLiteral(51)), "51", 15..17),
        (Ok(Token256::IntegerLiteral(1000)), "1_000", 19..24),
        (Ok(Token256::IntegerLiteral(1)), "1", 26..27),
        (Err(()), "_", 27..28),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/258
  mod issue_258 {
    use logos::Logos;

    #[derive(Logos)]
    #[logos(skip(r".*->.+\[", allow_greedy = true))]
    enum _Token258 {
      #[regex(r"->")]
      Arrow,
    }
  }

  // https://github.com/maciejhirsz/logos/issues/259
  mod issue_259 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token259 {
      #[regex(r#""(?:[^"\\]*(?:\\")?)*""#)]
      String,
    }

    #[test]
    fn test() -> LexTest<'static, Token259> {
      ensure_lex("\"", &[(Err(()), "\"", 0..1)]).map(drop)
    }

    #[derive(Logos, Debug)]
    enum _Token259_2 {
      #[regex(r"(A+.)*A+")]
      Varid,
    }
  }

  // https://github.com/maciejhirsz/logos/issues/261
  mod issue_261 {
    use logos::Logos;

    #[derive(Logos, Debug)]
    enum _Token261 {
      #[regex(r"([0123456789]|#_#)*#.#[0123456789](_|#_#)?")]
      Decimal,
      #[regex(r#"..*"#, allow_greedy = true)]
      BareIdentifier,
    }
  }

  // https://github.com/maciejhirsz/logos/issues/265
  mod issue_265 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token265 {
      #[regex(r"[ \t]+", priority = 1)]
      Whitespace = 0,
      #[regex(r"[a-zA-Z][a-zA-Z0-9]*", priority = 1)]
      Word,
      #[token("not", priority = 50)]
      Not,
      #[token("not in", priority = 60)]
      NotIn,
    }

    #[test]
    fn test_1() -> LexTest<'static, Token265> {
      ensure_lex("not", &[(Ok(Token265::Not), "not", 0..3)]).map(drop)
    }

    #[test]
    fn test_2() -> LexTest<'static, Token265> {
      ensure_lex("word not", &[
        (Ok(Token265::Word), "word", 0..4),
        (Ok(Token265::Whitespace), " ", 4..5),
        (Ok(Token265::Not), "not", 5..8),
      ])
      .map(drop)
    }

    #[test]
    fn test_3() -> LexTest<'static, Token265> {
      ensure_lex("not word", &[
        (Ok(Token265::Not), "not", 0..3),
        (Ok(Token265::Whitespace), " ", 3..4),
        (Ok(Token265::Word), "word", 4..8),
      ])
      .map(drop)
    }

    #[test]
    fn test_4() -> LexTest<'static, Token265> {
      ensure_lex("not in ", &[
        (Ok(Token265::NotIn), "not in", 0..6),
        (Ok(Token265::Whitespace), " ", 6..7),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/269
  mod issue_269 {
    use logos::Logos;

    #[derive(Logos, Debug)]
    enum Token269 {
      #[regex(r#""(?:|\\[^\n])*""#)]
      String,
    }

    #[test]
    fn test() {
      Token269::lexer("\"fubar\"").for_each(drop);
    }
  }

  // https://github.com/maciejhirsz/logos/issues/272
  mod issue_272 {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, Debug, PartialEq)]
    enum Token272 {
      #[token("other")]
      Other,
      #[regex(r#"-?[0-9][0-9_]?+"#)]
      Integer,
    }

    /// A token as the lexer returns it from `next`.
    type Lexed = Option<Result<Token272, ()>>;

    #[test]
    fn test() -> Compared<[Lexed; 2]> {
      let mut lex = Token272::lexer("32_212");

      ensure_observed(
        [lex.next(), lex.next()],
        [Some(Ok(Token272::Integer)), None],
        "digits and underscores up to the end of the input are one integer",
      )
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/336
  // reduced examples
  mod issue_336 {
    use logos::Logos;

    #[derive(Logos)]
    enum _Token336_1 {
      #[regex("(0+)*x?.0+", |_| { Err::<(), ()>(()) })]
      Float,
    }
    #[derive(Logos)]
    enum _Token336_2 {
      #[regex("(0+)*.0+")]
      Float,
    }
    #[derive(Logos)]
    enum _Token336_3 {
      #[regex("0*.0+")]
      Float,
    }
  }

  // https://github.com/maciejhirsz/logos/issues/384
  mod issue_384 {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, Debug, PartialEq)]
    enum Token384 {
      #[regex(r#"(?:/(?:\\.|[^\\/])+/[a-zA-Z]*)"#)]
      #[regex(r#"(?:"(?:(?:[^"\\])|(?:\\.))*")"#)]
      #[regex(r#"(?:'(?:(?:[^'\\])|(?:\\.))*')"#)]
      StringLiteral,
    }

    /// A token as the lexer returns it from `next`.
    type Lexed = Option<Result<Token384, ()>>;

    #[test]
    fn test() -> Compared<[Lexed; 2]> {
      let source = format!("\"{}\"", "a".repeat(1_000_000));
      let mut lex = Token384::lexer(&source);

      ensure_observed(
        [lex.next(), lex.next()],
        [Some(Ok(Token384::StringLiteral)), None],
        "a literal of a million characters is one token",
      )
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/394
  mod issue_394 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token394_1 {
      #[regex(r"([a-b]+\.)+[a-b]")]
      NestedIdentifier,
    }

    #[test]
    fn test_1() -> LexTest<'static, Token394_1> {
      ensure_lex("a.b", &[(Ok(Token394_1::NestedIdentifier), "a.b", 0..3)]).map(drop)
    }

    #[derive(Logos, Debug, Clone, PartialEq)]
    enum Token394_2 {
      #[regex(r"([a-b])+b")]
      ABPlusB,
    }

    #[test]
    fn test_2() -> LexTest<'static, Token394_2> {
      ensure_lex("ab", &[(Ok(Token394_2::ABPlusB), "ab", 0..2)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/420
  mod issue_420 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq)]
    #[logos(skip r".|[\r\n]")]
    enum Token420 {
      #[regex(r"[a-zA-Y]+", priority = 3)]
      WordExceptZ,
      #[regex(r"[0-9]+", priority = 3)]
      Number,
      #[regex(r"[a-zA-Z0-9]*[Z][a-zA-Z0-9]*", priority = 3)]
      TermWithZ,
    }

    #[test]
    fn test() -> LexTest<'static, Token420> {
      ensure_lex("hello 42world fooZfoo", &[
        (Ok(Token420::WordExceptZ), "hello", 0..5),
        (Ok(Token420::Number), "42", 6..8),
        (Ok(Token420::WordExceptZ), "world", 8..13),
        (Ok(Token420::TermWithZ), "fooZfoo", 14..21),
      ])
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/424
  // second example
  mod issue_424 {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, Debug, PartialEq)]
    enum Token424 {
      #[regex("c(a*b?)*c")]
      Token,
    }

    #[test]
    fn test() -> Compared<Option<Result<Token424, ()>>> {
      ensure_observed(
        Token424::lexer("c").next(),
        Some(Err(())),
        "the opening letter alone is an error, and lexing it ends",
      )
      .map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/456
  mod issue_456 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Debug, Clone, PartialEq, Logos)]
    enum Token456 {
      #[regex("a|a*b")]
      Matched,
    }

    #[test]
    fn test() -> LexTest<'static, Token456> {
      ensure_lex("aa", &[(Ok(Token456::Matched), "a", 0..1), (Ok(Token456::Matched), "a", 1..2)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/461
  mod issue_461 {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, Copy, PartialEq)]
    #[logos(skip r"[ \t]+")]
    #[logos(utf8 = false)]
    enum Token461 {
      #[regex("-?(0[xob])?[0-9][0-9_]*")]
      Int,
      #[token("-")]
      Dash,
    }

    #[test]
    fn test() -> LexTest<'static, Token461> {
      ensure_lex(b"-0x".as_slice(), &[(Ok(Token461::Int), b"-0", 0..2), (Err(()), b"x", 2..3)]).map(drop)
    }
  }

  // https://github.com/maciejhirsz/logos/issues/547
  // Source::read had integer overflow in the bounds check when offset is near usize::MAX,
  // which allowed the guard `offset + (Chunk::SIZE - 1) < self.len()` to evaluate to
  // true via wrapping, triggering UB in unsafe code.
  mod issue_547 {
    use logos::Source;
    use tests::Compared;
    use tests::ensure_observed;

    /// A pair and a byte read at the largest offset.
    type Reads = (Option<&'static [u8; 2]>, Option<u8>);

    #[test]
    fn read_overflow_returns_none() -> Compared<[Reads; 2]> {
      const BYTES: &[u8] = &[0; 8];
      let text = "hello";

      // usize::MAX wraps to 0 when added to any positive SIZE-1, so the old
      // guard was spuriously true; the fixed guard uses checked_add and must
      // return None here.
      ensure_observed(
        [
          (
            <[u8] as Source>::read::<&[u8; 2]>(BYTES, usize::MAX),
            <[u8] as Source>::read::<u8>(BYTES, usize::MAX),
          ),
          (
            <str as Source>::read::<&[u8; 2]>(text, usize::MAX),
            <str as Source>::read::<u8>(text, usize::MAX),
          ),
        ],
        [(None, None); 2],
        "a read at an offset that overflows is refused for bytes and for text",
      )
      .map(drop)
    }
  }
}
