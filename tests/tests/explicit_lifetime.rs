//! `#[logos(lifetime = ...)]` chooses which lifetime of the enum borrows from the source.

#[cfg(test)]
mod tests {
  mod static_concrete_type {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, PartialEq, Debug)]
    #[logos(lifetime = none)]
    #[logos(type T = &'static str)]
    enum Token<T> {
      #[token("fizz", |_| "fizz")]
      #[token("buzz", |_| "buzz")]
      Value(T),
    }

    /// A token as the lexer yields it.
    type Lexed = Result<Token<&'static str>, ()>;

    #[test]
    fn test() -> Compared<Vec<Lexed>> {
      let source = (7_u32..19)
        .map(|n| match (n.is_multiple_of(3), n.is_multiple_of(5)) {
          (true, true) => "fizzbuzz",
          (true, false) => "fizz",
          (false, true) => "buzz",
          (false, false) => "",
        })
        .collect::<String>();

      ensure_observed(
        <Token<&'static str> as Logos>::lexer(&source).collect(),
        vec![
          Ok(Token::Value("fizz")),
          Ok(Token::Value("buzz")),
          Ok(Token::Value("fizz")),
          Ok(Token::Value("fizz")),
          Ok(Token::Value("buzz")),
          Ok(Token::Value("fizz")),
        ],
        "tokens of a static type outlive the source they were lexed from",
      )
      .map(drop)
    }
  }

  mod static_concrete_type_reversed_attributes {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, PartialEq, Debug)]
    #[logos(type T = &'static str)]
    #[logos(lifetime = none)]
    enum Token<T> {
      #[token("fixed", |_| "fixed")]
      Value(T),
    }

    /// A token as the lexer returns it from `next`.
    type Lexed = Option<Result<Token<&'static str>, ()>>;

    #[test]
    fn preserves_static_type_configured_before_source_lifetime() -> Compared<[Lexed; 2]> {
      let mut lexer = <Token<&'static str> as Logos>::lexer("fixed");

      ensure_observed(
        [lexer.next(), lexer.next()],
        [Some(Ok(Token::Value("fixed"))), None],
        "the type is kept when it is configured before the source lifetime",
      )
      .map(drop)
    }
  }

  mod qualified_self_associated_type {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    trait Associated {
      type Value<'source>;
    }

    struct Concrete;

    impl Associated for Concrete {
      type Value<'source> = &'source str;
    }

    #[derive(Logos)]
    #[logos(type T = Concrete)]
    enum Token<'source, T: Associated> {
      #[regex("[a-z]+", |lex| lex.slice())]
      Word(<T as Associated>::Value<'source>),
    }

    #[test]
    fn substitutes_qualified_self_and_borrows_the_source() -> Compared<(Option<&'static str>, bool)> {
      let mut lexer = <Token<'_, Concrete> as Logos>::lexer("alpha");
      let word = lexer.next().and_then(Result::ok).map(|Token::Word(word)| word);

      ensure_observed(
        (word, lexer.next().is_none()),
        (Some("alpha"), true),
        "the associated type of the substituted parameter borrows the one word of the source",
      )
      .map(drop)
    }
  }

  mod lifetime_none {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, PartialEq, Debug)]
    #[logos(lifetime = none, skip ".")]
    enum Token<'s> {
      #[token("at", |_| "at")]
      At(&'s str),
    }

    #[test]
    fn test() -> Compared<Vec<Result<Token<'static>, ()>>> {
      let source = ('a'..='z')
        .flat_map(|first| ('a'..='z').map(move |second| format!("{first}{second}")))
        .collect::<String>();

      ensure_observed(
        <Token<'static> as Logos>::lexer(&source).collect(),
        vec![Ok(Token::At("at")), Ok(Token::At("at"))],
        "the lifetime of the enum is free for static payloads when none borrows from the source",
      )
      .map(drop)
    }
  }

  mod extras_non_source_lifetime {
    use std::sync::LazyLock;

    use logos::Lexer;
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, PartialEq, Debug)]
    #[logos(lifetime = none)]
    #[logos(extras = (usize, &'a [String]))]
    enum Token<'a> {
      #[regex("[0-9]+", |lex| {
            let idx = lex.slice().parse::<usize>().unwrap_or_default();
            lex.extras_mut().0 = lex.extras().0.saturating_add(idx);
            idx
        })]
      Offset(usize),
      #[token("idx", |lex| {
            let (idx, names) = *lex.extras();
            names.get(idx).map(String::as_str)
        })]
      Index(&'a str),
    }

    /// `a0` to `a98`, then `b0` to `b98`, and so on to `z98`.
    static NAMES: LazyLock<Vec<String>> = LazyLock::new(|| {
      ('a'..='z')
        .flat_map(|letter| (0..99).map(move |i| format!("{letter}{i}")))
        .collect()
    });

    #[allow(
      clippy::single_call_fn,
      reason = "the signature states that the source and the names in the extras have unrelated lifetimes"
    )]
    fn lexer<'s, 'a>(source: &'s str, names: &'a [String]) -> Lexer<'s, Token<'a>> {
      Token::lexer_with_extras(source, (0, names))
    }

    #[test]
    fn test() -> Compared<Vec<Result<Token<'static>, ()>>> {
      let source = String::from("266idx81idxidx7idx123idx");

      // The offsets add up to 266, 347, 354 and 477, and each letter has 99 names.
      ensure_observed(
        lexer(&source, &NAMES).collect(),
        vec![
          Ok(Token::Offset(266)),
          Ok(Token::Index("c68")),
          Ok(Token::Offset(81)),
          Ok(Token::Index("d50")),
          Ok(Token::Index("d50")),
          Ok(Token::Offset(7)),
          Ok(Token::Index("d57")),
          Ok(Token::Offset(123)),
          Ok(Token::Index("e81")),
        ],
        "tokens borrow from the extras, and not from the source that is dropped first",
      )
      .map(drop)
    }
  }

  mod multiple_lifetimes {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, PartialEq, Debug)]
    #[logos(lifetime = 's)]
    #[logos(skip " +")]
    enum Token<'s, 'a> {
      #[regex(r"[a-z]+", |lex| {
            let upper: &'static str = lex.slice().to_uppercase().leak();
            upper
        })]
      Capital(&'a str),
      #[regex(r"\([a-z]+\)")]
      Raw(&'s str),
    }

    /// A token without its borrow of the source.
    #[derive(Debug, PartialEq)]
    enum Seen {
      Capital(&'static str),
      Raw(String),
    }

    #[test]
    fn test() -> Compared<Vec<Result<Seen, ()>>> {
      let source = String::from("a (bc) def (ghijk) lm");

      let seen = <Token<'_, 'static> as Logos>::lexer(&source)
        .map(|lexed| {
          lexed.map(|token| match token {
            Token::Capital(text) => Seen::Capital(text),
            Token::Raw(text) => Seen::Raw(text.to_owned()),
          })
        })
        .collect();

      ensure_observed(
        seen,
        vec![
          Ok(Seen::Capital("A")),
          Ok(Seen::Raw("(bc)".to_owned())),
          Ok(Seen::Capital("DEF")),
          Ok(Seen::Raw("(ghijk)".to_owned())),
          Ok(Seen::Capital("LM")),
        ],
        "one lifetime borrows from the source while the other holds static text",
      )
      .map(drop)
    }
  }

  mod multiple_lifetimes_convoluted {
    use std::marker::PhantomData;

    use logos::Filter;
    use logos::Lexer;
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos, PartialEq, Debug)]
    #[logos(lifetime = 's)]
    #[logos(extras = &'e mut dyn FnMut(u32) -> u32)]
    #[logos(skip " +")]
    enum Token<'a, 's, 'e> {
      #[regex(r"[0-9]+", |lex| lex.slice().parse::<u32>().map_or(Filter::Skip, |n| Filter::Emit((lex.extras_mut())(n))))]
      Num(u32),
      #[regex(r"[a-z]+", |lex| {
            let upper: &'static str = lex.slice().to_uppercase().leak();
            upper
        })]
      Capital(&'a str),
      #[regex(r"\([a-z]+\)")]
      Raw(&'s str),
      _Unreachable(PhantomData<&'e ()>),
    }

    /// A token without its borrows of the source and of the extras.
    #[derive(Debug, PartialEq)]
    enum Seen {
      Num(u32),
      Capital(&'static str),
      Raw(String),
      Marker,
    }

    /// The callback that the lexer borrows as its extras.
    type Callback<'e> = &'e mut dyn FnMut(u32) -> u32;

    /// Every token of a source, in the order the lexer yields them.
    type SeenTokens = Vec<Result<Seen, ()>>;

    /// Every token of a fixed source, then the callback that was lent to the lexer as its extras.
    #[allow(
      clippy::single_call_fn,
      reason = "returning the extras from a function shows that their lifetime outlasts the lexer and its source"
    )]
    fn lex<'e>(f: Callback<'e>) -> (SeenTokens, Callback<'e>) {
      let source = String::from("6 upper 1 (lower) (a) 0 17 b");
      let mut lexer: Lexer<'_, Token<'static, '_, 'e>> = Token::lexer_with_extras(&source, f);

      let seen = lexer
        .by_ref()
        .map(|lexed| {
          lexed.map(|token| match token {
            Token::Num(n) => Seen::Num(n),
            Token::Capital(text) => Seen::Capital(text),
            Token::Raw(text) => Seen::Raw(text.to_owned()),
            Token::_Unreachable(PhantomData) => Seen::Marker,
          })
        })
        .collect();

      (seen, lexer.into_extras())
    }

    #[test]
    fn test() -> Compared<(SeenTokens, u32)> {
      let mut total = 0_u32;
      let mut f = |n| {
        total = total.saturating_mul(10).saturating_add(n);
        total
      };

      let (seen, returned) = lex(&mut f);
      ensure_observed(
        (seen, returned(0)),
        (
          vec![
            Ok(Seen::Num(6)),
            Ok(Seen::Capital("UPPER")),
            Ok(Seen::Num(61)),
            Ok(Seen::Raw("(lower)".to_owned())),
            Ok(Seen::Raw("(a)".to_owned())),
            Ok(Seen::Num(610)),
            Ok(Seen::Num(6117)),
            Ok(Seen::Capital("B")),
          ],
          61170,
        ),
        "the callback in the extras sees every number, and is usable again once the lexer is gone",
      )
      .map(drop)
    }
  }

  mod lifetime_bounds {
    use logos::Logos;
    use tests::Compared;
    use tests::ensure_observed;

    #[derive(Logos)]
    #[logos(lifetime = 's)]
    #[logos(extras = &'a str)]
    #[logos(skip ", *")]
    enum Token<'s: 'a, 'a> {
      #[regex("STORE [a-z]+", |lex| {
            *lex.extras_mut() = lex.slice().trim_start_matches("STORE ");
            lex.slice()
        })]
      Store(&'s str),
      #[token("LOAD", |lex| *lex.extras())]
      Load(&'a str),
    }

    /// What every load returned, then what every store kept.
    type LoadsAndStores = (Vec<String>, Vec<String>);

    #[test]
    fn test() -> Compared<LoadsAndStores> {
      let source = String::from("LOAD, STORE abc, STORE eee, LOAD, LOAD, STORE xyz, LOAD");
      let extras = String::from("init");

      let mut stored = Vec::new();
      let mut loaded = Vec::new();
      for token in Token::lexer_with_extras(&source, &extras) {
        match token {
          Ok(Token::Load(text)) => loaded.push(text.to_owned()),
          Ok(Token::Store(text)) => stored.push(text),
          Err(()) => (),
        }
      }
      // The stored slices borrow from the source alone, so they outlive the initial extras.
      drop(extras);

      ensure_observed(
        (loaded, stored.into_iter().map(str::to_owned).collect()),
        (
          ["init", "eee", "eee", "xyz"].map(str::to_owned).to_vec(),
          ["STORE abc", "STORE eee", "STORE xyz"].map(str::to_owned).to_vec(),
        ),
        "each load returns what was stored last, starting from the initial extras",
      )
      .map(drop)
    }
  }
}
