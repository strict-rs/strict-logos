//! Throughput of a lexer over identifiers, over keywords with punctuation, and over string
//! literals.

use std::hint::black_box;

use criterion::Criterion;
use criterion::Throughput;
use logos::Logos;

/// Tokens of a small programming language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Logos)]
enum Token {
  /// One whitespace character, which the lexer skips.
  #[regex(r"[ \n\t\f]", logos::skip)]
  Whitespace,

  /// A name.
  #[regex("[a-zA-Z_$][a-zA-Z0-9_$]*")]
  Identifier,

  /// A string literal with escapes.
  #[regex(r#""([^"\\]|\\t|\\u|\\n|\\")*""#)]
  String,

  /// The keyword `private`.
  #[token("private")]
  Private,

  /// The keyword `primitive`.
  #[token("primitive")]
  Primitive,

  /// The keyword `protected`.
  #[token("protected")]
  Protected,

  /// The keyword `in`.
  #[token("in")]
  In,

  /// The keyword `instanceof`.
  #[token("instanceof")]
  Instanceof,

  /// `.`
  #[token(".")]
  Accessor,

  /// `...`
  #[token("...")]
  Ellipsis,

  /// `(`
  #[token("(")]
  ParenOpen,

  /// `)`
  #[token(")")]
  ParenClose,

  /// `{`
  #[token("{")]
  BraceOpen,

  /// `}`
  #[token("}")]
  BraceClose,

  /// `+`
  #[token("+")]
  OpAddition,

  /// `++`
  #[token("++")]
  OpIncrement,

  /// `=`
  #[token("=")]
  OpAssign,

  /// `==`
  #[token("==")]
  OpEquality,

  /// `===`
  #[token("===")]
  OpStrictEquality,

  /// `=>`
  #[token("=>")]
  FatArrow,
}

/// Thirty lines of keywords, operators and punctuation.
static SOURCE: &str = "
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
foobar(protected primitive private instanceof in) { + ++ = == === => }
";

/// One sentence of identifiers, thirteen times.
static IDENTIFIERS: &str =
  "It was the year when they finally immanentized the Eschaton It was the year when they finally immanentized the Eschaton It was the \
   year when they finally immanentized the Eschaton It was the year when they finally immanentized the Eschaton It was the year when they \
   finally immanentized the Eschaton It was the year when they finally immanentized the Eschaton It was the year when they finally \
   immanentized the Eschaton It was the year when they finally immanentized the Eschaton It was the year when they finally immanentized \
   the Eschaton It was the year when they finally immanentized the Eschaton It was the year when they finally immanentized the Eschaton \
   It was the year when they finally immanentized the Eschaton It was the year when they finally immanentized the Eschaton";

/// Twelve string literals with escapes, four times.
static STRINGS: &str = r#""tree" "to" "a" "graph" "that can" "more adequately represent" "loops and arbitrary state jumps" "with\"\"\"out" "the\n\n\n\n\n" "expl\"\"\"osive" "nature\"""of trying to build up all possible permutations in a tree." "tree" "to" "a" "graph" "that can" "more adequately represent" "loops and arbitrary state jumps" "with\"\"\"out" "the\n\n\n\n\n" "expl\"\"\"osive" "nature\"""of trying to build up all possible permutations in a tree." "tree" "to" "a" "graph" "that can" "more adequately represent" "loops and arbitrary state jumps" "with\"\"\"out" "the\n\n\n\n\n" "expl\"\"\"osive" "nature\"""of trying to build up all possible permutations in a tree." "tree" "to" "a" "graph" "that can" "more adequately represent" "loops and arbitrary state jumps" "with\"\"\"out" "the\n\n\n\n\n" "expl\"\"\"osive" "nature\"""of trying to build up all possible permutations in a tree.""#;

/// Each benchmarked source with the name it is reported under.
static CANDIDATES: [(&str, &str); 3] = [
  ("identifiers", IDENTIFIERS),
  ("keywords_operators_and_punctators", SOURCE),
  ("strings", STRINGS),
];

/// Measure `lex` over every candidate source, reported as the group `name` in bytes per second.
fn bench_group<Output>(criterion: &mut Criterion, name: &str, lex: impl Fn(&'static str) -> Output) {
  let mut group = criterion.benchmark_group(name);

  for (label, source) in CANDIDATES {
    let bytes = u64::try_from(source.len()).unwrap_or(u64::MAX);
    let _measured = group
      .throughput(Throughput::Bytes(bytes))
      .bench_with_input(label, &source, |bencher, &input| bencher.iter(|| lex(input)));
  }

  group.finish();
}

/// Run both benchmark groups as the command line configures them, then print the summary.
fn main() {
  let mut criterion = Criterion::default().configure_from_args();

  bench_group(&mut criterion, "iterate", |source| {
    for token in Token::lexer(source) {
      let _kept: Result<Token, ()> = black_box(token);
    }
  });
  bench_group(&mut criterion, "count_ok", |source| {
    Token::lexer(source).filter_map(Result::ok).count()
  });

  criterion.final_summary();
}
