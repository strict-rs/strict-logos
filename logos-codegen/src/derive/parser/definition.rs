//! The literal and options of a `#[token]`, `#[regex]` or `#[logos(skip ...)]` definition.

use proc_macro2::Ident;
use proc_macro2::Span;
use syn::LitByteStr;
use syn::LitStr;
use syn::parse::Parse;
use syn::parse::ParseStream;
use syn::spanned::Spanned as _;

use super::Parser;
use super::ignore_flags::IgnoreFlags;
use super::nested::NestedValue;
use crate::derive::leaf::Callback;

/// Upper-case hexadecimal digits, for escaping bytes outside ASCII.
const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";

/// A pattern literal with its options.
pub(super) struct Definition {
  /// The pattern.
  pub(super) literal:      Literal,
  /// The `priority = ...` option.
  pub(super) priority:     Option<usize>,
  /// The callback, given by position or as `callback = ...`.
  pub(super) callback:     Option<Callback>,
  /// The `allow_greedy = ...` option.
  pub(super) allow_greedy: Option<bool>,
  /// The `ignore(...)` option.
  pub(super) ignore_flags: IgnoreFlags,
}

/// A string or byte string literal.
pub(super) enum Literal {
  /// A string literal.
  Utf8(LitStr),
  /// A byte string literal.
  Bytes(LitByteStr),
}

impl Literal {
  /// Escape this literal into a `regex_syntax` compatible pattern string.
  /// - `literal`: if true, escape any metacharacters in the pattern so that it matches literally.
  ///   This is necessary so that literal byte strings can be implemented properly.
  pub(super) fn escape(&self, literal: bool) -> String {
    match *self {
      Self::Utf8(ref lit_str) if literal => regex_syntax::escape(&lit_str.value()),
      Self::Utf8(ref lit_str) => lit_str.value(),
      Self::Bytes(ref lit_byte_str) => {
        let mut pattern = String::new();
        for byte in lit_byte_str.value() {
          push_pattern_byte(&mut pattern, byte, literal);
        }
        pattern
      }
    }
  }

  /// The literal as written.
  pub(super) fn token(&self) -> proc_macro2::Literal {
    match *self {
      Self::Utf8(ref lit_str) => lit_str.token(),
      Self::Bytes(ref lit_byte_str) => lit_byte_str.token(),
    }
  }

  /// Whether this is a string literal, which matches Unicode text.
  pub(super) const fn unicode(&self) -> bool {
    matches!(*self, Self::Utf8(_))
  }

  /// Where the literal is written.
  pub(super) fn span(&self) -> Span {
    match *self {
      Self::Utf8(ref string) => string.span(),
      Self::Bytes(ref bytes) => bytes.span(),
    }
  }
}

/// Append the pattern for one byte of a byte string literal: a hexadecimal escape outside ASCII,
/// otherwise the character, escaped when `literal` is set.
#[allow(
  clippy::single_call_fn,
  reason = "each byte of a byte string becomes a pattern fragment chosen by its range and the literal flag"
)]
fn push_pattern_byte(pattern: &mut String, byte: u8, literal: bool) {
  if !byte.is_ascii() {
    pattern.push_str("\\x");
    let digits = [byte >> 4_u8, byte & 0x0F].map(|digit| HEX_DIGITS.get(usize::from(digit)));
    pattern.extend(digits.into_iter().flatten().map(|&hex| char::from(hex)));
  } else if literal {
    regex_syntax::escape_into(char::from(byte).encode_utf8(&mut [0; 4]), pattern);
  } else {
    pattern.push(char::from(byte));
  }
}

impl Parse for Literal {
  fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
    let lookahead = input.lookahead1();
    if lookahead.peek(LitStr) {
      Ok(Self::Utf8(input.parse()?))
    } else if lookahead.peek(LitByteStr) {
      Ok(Self::Bytes(input.parse()?))
    } else {
      Err(lookahead.error())
    }
  }
}

impl Definition {
  /// A definition of `literal` with no options.
  pub(super) fn new(literal: Literal) -> Self {
    Self {
      literal,
      priority: None,
      callback: None,
      allow_greedy: None,
      ignore_flags: IgnoreFlags::default(),
    }
  }

  /// Apply the named option `name`, reporting invalid values to `parser`.
  pub(super) fn named_attr(&mut self, name: &Ident, setting: NestedValue, parser: &mut Parser) {
    match (name.to_string().as_str(), setting) {
      ("priority", NestedValue::Assign(tokens)) => {
        let Ok(prio) = tokens.to_string().parse() else {
          parser.err("Expected an unsigned integer", tokens.span());
          return;
        };

        if self.priority.replace(prio).is_some() {
          parser.err("Resetting previously set priority", tokens.span());
        }
      }
      ("priority", _) => parser.err("Expected: priority = <integer>", name.span()),
      ("callback", NestedValue::Assign(tokens)) => {
        let span = tokens.span();
        let Some(callback) = parser.parse_callback(tokens) else {
          parser.err("Not a valid callback", span);
          return;
        };

        if let Some(previous) = self.callback.replace(callback) {
          let joined = span.join(name.span()).unwrap_or(span);
          parser.errors.conflict(
            "Callback has been already set",
            joined,
            "Previous callback set here",
            previous.span(),
          );
        }
      }
      ("callback", _) => parser.err("Expected: callback = ...", name.span()),
      ("ignore", NestedValue::Group(tokens)) => self.ignore_flags.parse_group(name, tokens, parser),
      ("ignore", _) => parser.err("Expected: ignore(<flag>, ...)", name.span()),
      ("allow_greedy", NestedValue::Assign(tokens)) => {
        let Ok(allow) = tokens.to_string().parse() else {
          parser.err("Expected `true` or `false`", tokens.span());
          return;
        };

        if self.allow_greedy.replace(allow).is_some() {
          parser.err("Resetting previously set allow_greedy", tokens.span());
        }
      }
      ("allow_greedy", _) => parser.err("Expected: allow_greedy = ...", name.span()),
      (unknown, _) => parser.err(
        format!("Unknown nested attribute: {unknown}\n\nExpected one of: priority, callback, ignore, allow_greedy"),
        name.span(),
      ),
    }
  }
}
