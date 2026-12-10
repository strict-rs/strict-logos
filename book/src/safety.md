# Safe Code

**Logos** contains no `unsafe` code, and neither does the code that the `Logos` derive macro generates. Lexers can be used in crates with `#![forbid(unsafe_code)]`, and there is no feature to turn on or off.

The runtime also does not panic on any input. Every place where the input decides whether an operation can succeed returns an `Option` or a `Result`.

## What the lexer checks

- **Reads.** The generated code reads the input through `Source::read`, which returns `None` when the requested bytes do not all lie within the source.
- **Tokens.** When the generated code has found the end of a token, the lexer splits the remaining input at that offset once, with `Source::split_slice`. `Lexer::slice` and `Lexer::remainder` return the two parts of that split, so they need no further checks.
- **Bumps.** `Lexer::bump` returns a `Result`. It refuses an offset that overflows, lies past the end of the source or, for a `str` source, falls inside a UTF-8 code point. The lexer is unchanged when it refuses.

```rust,no_run,noplayground
use logos::{BumpError, Logos};

#[derive(Logos, Debug, PartialEq)]
enum Token {
    #[token("<")]
    Open,
}

let mut lex = Token::lexer("<é>");
assert_eq!(lex.next(), Some(Ok(Token::Open)));

// One more byte would end the token inside `é`.
assert_eq!(lex.bump(1), Err(BumpError::Boundary { offset: 2 }));
assert_eq!(lex.slice(), "<");

assert_eq!(lex.bump(2), Ok(()));
assert_eq!(lex.slice(), "<é");
```

A callback that bumps the lexer decides what a refused bump means for its token. It can return `false`, `None` or an error of its own:

```rust,no_run,noplayground
fn comment(lex: &mut Lexer<Token>) -> bool {
    lex.remainder()
        .find("*/")
        .is_some_and(|end| lex.bump(end + 2).is_ok())
}
```

## Sources that refuse a token

The sources that the derive macro supports, `str` and `[u8]`, never refuse the end of a token that the generated code has found.

A `Source` that you implement yourself can refuse it by returning `None` from `Source::split_slice`. The rest of the input then becomes one error token: `next` returns the default error, `slice` and `span` cover everything that was left, and the following call to `next` returns `None`.

## Speed

Checked access costs time, mostly for inputs made of many short tokens. The benchmarks in the `tests` crate measure a lexer over identifiers, over keywords with punctuation and over string literals:

```bash
cargo bench -p tests
```
