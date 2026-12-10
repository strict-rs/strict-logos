//! Lexers that must compile without `std` and without an allocator.

#![no_std]

use logos::Lexer;
use logos::Logos;

/// Combined K=V tokens
#[derive(Logos, Debug, PartialEq, Clone)]
#[logos(skip r"\s+")]
pub enum KeyValueToken<'s> {
  /// A run of capital letters.
  #[regex("([A-Z]+)", |lex| lex.slice())]
  MaybeKey(&'s str),
  /// A run of digits.
  #[regex("([0-9]+)", |lex| lex.slice())]
  MaybeValue(&'s str),
}

/// Key only tokens
#[derive(Logos, Debug, PartialEq, Clone)]
#[logos(skip r"\s+")]
pub enum KeyToken<'s> {
  /// A run of capital letters.
  #[regex("([A-Z]+)", |lex| lex.slice())]
  MaybeKey(&'s str),
}

/// Value only tokens
#[derive(Logos, Debug, PartialEq, Clone)]
#[logos(skip r"\s+")]
pub enum ValueToken<'s> {
  /// A run of digits.
  #[regex("([0-9]+)", |lex| lex.slice())]
  MaybeValue(&'s str),
}

/// Morphed K=V entry
#[inline]
pub fn parse_kv_morphed<'raw, U, F: FnMut(&mut U, KeyToken<'raw>, ValueToken<'raw>)>(user: &mut U, input: &'raw str, mut f: F) {
  let mut lexer: Lexer<'raw, KeyToken<'raw>> = KeyToken::lexer(input);

  while let Some(Ok(key_token)) = lexer.next() {
    let mut val_lexer: Lexer<'raw, ValueToken<'raw>> = lexer.morph();
    if let Some(Ok(val_token)) = val_lexer.next() {
      f(user, key_token, val_token);
    }
    lexer = val_lexer.morph();
  }
}

/// Non-Morphed K=V entry
#[inline]
pub fn parse_kv<'raw, U, F: FnMut(&mut U, KeyValueToken<'raw>)>(user: &mut U, input: &'raw str, mut f: F) {
  let mut lexer: Lexer<'raw, KeyValueToken<'raw>> = KeyValueToken::lexer(input);

  while let Some(Ok(key_val_token)) = lexer.next() {
    f(user, key_val_token);
  }
}

#[cfg(test)]
mod self_test {
  use strict_test_support::ComparisonFailure;
  use strict_test_support::ensure_eq;

  use super::KeyToken;
  use super::KeyValueToken;
  use super::ValueToken;
  use super::parse_kv;
  use super::parse_kv_morphed;

  /// How many pairs were found, and the last one.
  type Pairs = (usize, Option<(KeyToken<'static>, ValueToken<'static>)>);

  /// The tokens that were found, in a fixed array because nothing here allocates, and their count.
  type Collected = ([Option<KeyValueToken<'static>>; 2], usize);

  #[test]
  fn morphed() -> Result<(), ComparisonFailure<Pairs, Pairs>> {
    let mut pairs: Pairs = (0, None);
    parse_kv_morphed(&mut pairs, "AAA000", |found, key, value| {
      found.0 = found.0.saturating_add(1);
      found.1 = Some((key, value));
    });

    ensure_eq(
      pairs,
      (1, Some((KeyToken::MaybeKey("AAA"), ValueToken::MaybeValue("000")))),
      "morphing between a key lexer and a value lexer yields the one pair",
    )
    .map(drop)
  }

  #[test]
  fn not_morphed() -> Result<(), ComparisonFailure<Collected, Collected>> {
    let mut collected: Collected = ([const { None }; 2], 0);
    parse_kv(&mut collected, "AAA000", |found, token| {
      if let Some(slot) = found.0.get_mut(found.1) {
        *slot = Some(token);
      }
      found.1 = found.1.saturating_add(1);
    });

    ensure_eq(
      collected,
      (
        [
          Some(KeyValueToken::MaybeKey("AAA")),
          Some(KeyValueToken::MaybeValue("000")),
        ],
        2,
      ),
      "one lexer for both kinds yields the key and then the value",
    )
    .map(drop)
  }
}
