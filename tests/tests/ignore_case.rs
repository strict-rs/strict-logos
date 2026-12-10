//! `ignore(case)` matches either case, for ASCII letters in byte lexers and for all letters in
//! text lexers.

#[cfg(test)]
mod tests {
  mod ignore_ascii_case {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq, Eq)]
    #[logos(skip " +")]
    #[logos(utf8 = false)]
    enum Words {
      #[token(b"lOwERCaSe", ignore(case))]
      Lowercase,
      #[token(b"or", ignore(case))]
      Or,
      #[token(b"UppeRcaSE", ignore(case))]
      Uppercase,
      #[token(b":", ignore(case))]
      Colon,
      #[token(b"ThAT", ignore(case))]
      That,
      #[token(b"IS", ignore(case))]
      Is,
      #[token(b"the", ignore(case))]
      The,
      #[token(b"QuEsTiOn", ignore(case))]
      Question,

      #[token(b"MON", ignore(case))]
      Mon,
      // "frèRE
      #[token(b"fr\xC3\xA8RE", ignore(case))]
      Frere,
      // "ÉTAIT"
      #[token(b"\xC3\x89TAIT", ignore(case))]
      Etait,
      // "là"
      #[token(b"l\xC3\xA0", ignore(case))]
      La,
      #[token(b"cET", ignore(case))]
      Cet,
      // "éTé"
      #[token(b"\xC3\xA9T\xC3\xA9", ignore(case))]
      Ete,
    }

    #[test]
    fn tokens_simple() -> LexTest<'static, Words> {
      ensure_lex(b"LowErcase or UppeRCase: ThAT iS tHe question".as_slice(), &[
        (Ok(Words::Lowercase), b"LowErcase", 0..9),
        (Ok(Words::Or), b"or", 10..12),
        (Ok(Words::Uppercase), b"UppeRCase", 13..22),
        (Ok(Words::Colon), b":", 22..23),
        (Ok(Words::That), b"ThAT", 24..28),
        (Ok(Words::Is), b"iS", 29..31),
        (Ok(Words::The), b"tHe", 32..35),
        (Ok(Words::Question), b"question", 36..44),
      ])
      .map(drop)
    }

    #[test]
    fn tokens_nonascii() -> LexTest<'static, Words> {
      // "Mon Frère Était lÀ cet Été"
      ensure_lex("Mon Fr\u{e8}re \u{c9}tait l\u{c0} cet \u{c9}t\u{e9}".as_bytes(), &[
        (Ok(Words::Mon), b"Mon", 0..3),
        (Ok(Words::Frere), "Fr\u{e8}re".as_bytes(), 4..10),
        (Ok(Words::Etait), "\u{c9}tait".as_bytes(), 11..17),
        // "lÀ", cut inside its second character
        (Err(()), b"l\xC3", 18..20),
        (Err(()), b"\x80", 20..21),
        (Ok(Words::Cet), b"cet", 22..25),
        (Err(()), b"\xC3\x89t", 26..29),
        (Err(()), b"\xC3\xA9", 29..31),
      ])
      .map(drop)
    }

    #[derive(Logos, Debug, Clone, PartialEq, Eq)]
    #[logos(skip " +")]
    #[logos(utf8 = false)]
    enum Letters {
      #[regex(b"a", ignore(case))]
      Single,
      #[regex("bc", ignore(case))]
      Concat,
      #[regex("[de]", ignore(case))]
      Altern,
      #[regex("f+", ignore(case))]
      Loop,
      #[regex("gg?", ignore(case))]
      Maybe,
      #[regex("[h-k]+", ignore(case))]
      Range,

      #[regex("(?-u)à", ignore(case))]
      NaSingle,
      #[regex("(?-u)éèd", ignore(case))]
      NaConcat,
      // "[cûü]+"
      #[regex(b"(c|\xC3\xBB|\xC3\xBC)+", ignore(case))]
      NaAltern,
      // "i§?"
      #[regex(b"i(\xC2\xA7)?", priority = 3, ignore(case))]
      NaMaybe,
      #[regex("((?i-u:[x-z])|[{-É])+")]
      NaRange,
    }

    #[test]
    fn regex_simple() -> LexTest<'static, Letters> {
      ensure_lex(b"aA BCbC DdEE fFff g gg hHiIjJkK".as_slice(), &[
        (Ok(Letters::Single), b"a", 0..1),
        (Ok(Letters::Single), b"A", 1..2),
        (Ok(Letters::Concat), b"BC", 3..5),
        (Ok(Letters::Concat), b"bC", 5..7),
        (Ok(Letters::Altern), b"D", 8..9),
        (Ok(Letters::Altern), b"d", 9..10),
        (Ok(Letters::Altern), b"E", 10..11),
        (Ok(Letters::Altern), b"E", 11..12),
        (Ok(Letters::Loop), b"fFff", 13..17),
        (Ok(Letters::Maybe), b"g", 18..19),
        (Ok(Letters::Maybe), b"gg", 20..22),
        (Ok(Letters::Range), b"hHiIjJkK", 23..31),
      ])
      .map(drop)
    }

    #[test]
    fn regex_nonascii() -> LexTest<'static, Letters> {
      // "à À éèD Éèd CcûÛüÜC i i§ xXyYzZ|{}"
      ensure_lex(
        "\u{e0} \u{c0} \u{e9}\u{e8}D \u{c9}\u{e8}d Cc\u{fb}\u{db}\u{fc}\u{dc}C i i\u{a7} xXyYzZ|{}".as_bytes(),
        &[
          (Ok(Letters::NaSingle), "\u{e0}".as_bytes(), 0..2),
          (Ok(Letters::NaRange), "\u{c0}".as_bytes(), 3..5),
          (Ok(Letters::NaConcat), "\u{e9}\u{e8}D".as_bytes(), 6..11),
          (Ok(Letters::NaRange), "\u{c9}".as_bytes(), 12..14),
          // the two bytes of "è"
          (Err(()), b"\xC3", 14..15),
          (Err(()), b"\xA8", 15..16),
          (Ok(Letters::Altern), b"d", 16..17),
          (Ok(Letters::NaAltern), "Cc\u{fb}".as_bytes(), 18..22),
          // the two bytes of "Û"
          (Err(()), b"\xC3", 22..23),
          (Err(()), b"\x9B", 23..24),
          (Ok(Letters::NaAltern), "\u{fc}".as_bytes(), 24..26),
          // the two bytes of "Ü"
          (Err(()), b"\xC3", 26..27),
          (Err(()), b"\x9C", 27..28),
          (Ok(Letters::NaAltern), b"C", 28..29),
          (Ok(Letters::NaMaybe), b"i", 30..31),
          (Ok(Letters::NaMaybe), "i\u{a7}".as_bytes(), 32..35),
          (Ok(Letters::NaRange), b"xXyYzZ|{}", 36..45),
        ],
      )
      .map(drop)
    }
  }

  mod ignore_case {
    use logos::Logos;
    use tests::LexTest;
    use tests::ensure_lex;

    #[derive(Logos, Debug, Clone, PartialEq, Eq)]
    #[logos(skip " +")]
    enum Words {
      #[token("élÉphAnt", ignore(case))]
      Elephant,
      #[token("ÉlèvE", ignore(case))]
      Eleve,
      #[token("à", ignore(case))]
      AGrave,

      #[token("[abc]+", ignore(case))]
      Abc,
    }

    #[test]
    fn tokens() -> LexTest<'static, Words> {
      // "ÉLÉPHANT Éléphant ÉLèVE à À a"
      ensure_lex("\u{c9}L\u{c9}PHANT \u{c9}l\u{e9}phant \u{c9}L\u{e8}VE \u{e0} \u{c0} a", &[
        (Ok(Words::Elephant), "\u{c9}L\u{c9}PHANT", 0..10),
        (Ok(Words::Elephant), "\u{c9}l\u{e9}phant", 11..21),
        (Ok(Words::Eleve), "\u{c9}L\u{e8}VE", 22..29),
        (Ok(Words::AGrave), "\u{e0}", 30..32),
        (Ok(Words::AGrave), "\u{c0}", 33..35),
        (Err(()), "a", 36..37),
      ])
      .map(drop)
    }

    #[test]
    fn tokens_regex_escaped() -> LexTest<'static, Words> {
      ensure_lex("[abc]+ abccBA", &[
        (Ok(Words::Abc), "[abc]+", 0..6),
        (Err(()), "a", 7..8),
        (Err(()), "b", 8..9),
        (Err(()), "c", 9..10),
        (Err(()), "c", 10..11),
        (Err(()), "B", 11..12),
        (Err(()), "A", 12..13),
      ])
      .map(drop)
    }

    #[derive(Logos, Clone, PartialEq, Eq, Debug)]
    #[logos(skip " +")]
    enum Sink {
      #[regex("[abcéà]+", ignore(case))]
      Letters,
      #[regex("[0-9]+", ignore(case))]
      Numbers,
      #[regex("ééààé", ignore(case))]
      Sequence,
    }

    #[test]
    fn regex() -> LexTest<'static, Sink> {
      // "aabbccééààéé 00123 ééààé ABCÉÀÀ ÉÉàÀÉ"
      ensure_lex(
        "aabbcc\u{e9}\u{e9}\u{e0}\u{e0}\u{e9}\u{e9} 00123 \u{e9}\u{e9}\u{e0}\u{e0}\u{e9} ABC\u{c9}\u{c0}\u{c0} \
         \u{c9}\u{c9}\u{e0}\u{c0}\u{c9}",
        &[
          (Ok(Sink::Letters), "aabbcc\u{e9}\u{e9}\u{e0}\u{e0}\u{e9}\u{e9}", 0..18),
          (Ok(Sink::Numbers), "00123", 19..24),
          (Ok(Sink::Sequence), "\u{e9}\u{e9}\u{e0}\u{e0}\u{e9}", 25..35),
          (Ok(Sink::Letters), "ABC\u{c9}\u{c0}\u{c0}", 36..45),
          (Ok(Sink::Sequence), "\u{c9}\u{c9}\u{e0}\u{c0}\u{c9}", 46..56),
        ],
      )
      .map(drop)
    }
  }
}
