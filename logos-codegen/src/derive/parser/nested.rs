//! Splitting the tokens of an attribute into comma-separated nested items.

use proc_macro2::Ident;
use proc_macro2::Literal;
use proc_macro2::TokenStream;
use proc_macro2::TokenTree;
use proc_macro2::token_stream::IntoIter as TokenIter;
use quote::quote;
use syn::parse::Parse;

use crate::derive::util::expect_punct;
use crate::derive::util::is_punct;

/// The value after the name of a nested item.
pub(super) enum NestedValue {
  /// `name = ...`
  Assign(TokenStream),
  /// `name "literal"`
  Literal(Literal),
  /// `name(...)`
  Group(TokenStream),
  /// `name ident = ...`
  KeywordAssign(Ident, TokenStream),
}

/// One comma-separated item of an attribute.
pub(super) enum Nested {
  /// Unnamed nested attribute, such as a string,
  /// callback closure, or a lone ident/path
  ///
  /// Note: a lone ident will be Named with no value instead
  Unnamed(TokenStream),
  /// Named: name ...
  Named(Ident, NestedValue),
  /// Unexpected token,
  Unexpected(TokenStream),
}

/// An iterator over the nested items of an attribute.
pub(super) struct AttributeParser {
  /// The tokens not read yet.
  inner: TokenIter,
}

impl AttributeParser {
  /// Read the nested items of `stream`.
  pub(super) fn new(stream: TokenStream) -> Self {
    Self {
      inner: stream.into_iter()
    }
  }

  /// Parse the tokens up to the next comma as `T`, or `None` when there are none.
  pub(super) fn parsed<T>(&mut self) -> Option<syn::Result<T>>
  where
    T: Parse,
  {
    let tokens = self.collect_tail(TokenStream::new());

    if tokens.is_empty() {
      return None;
    }

    Some(syn::parse2(tokens))
  }

  /// The next token, or `None` at a comma or the end.
  fn next_tt(&mut self) -> Option<TokenTree> {
    expect_punct(self.inner.next(), ',')
  }

  /// `first` followed by the tokens up to the next comma.
  fn collect_tail<T>(&mut self, first: T) -> TokenStream
  where
    T: Into<TokenStream>,
  {
    let mut out = first.into();

    while let Some(tt) = self.next_tt() {
      out.extend(Some(tt));
    }

    out
  }

  /// An unnamed item that starts with the identifier `first`.
  fn parse_unnamed(&mut self, first: Ident, next: TokenTree) -> Nested {
    let mut out = TokenStream::from(TokenTree::Ident(first));

    out.extend(self.collect_tail(next));

    Nested::Unnamed(out.into_iter().collect())
  }

  /// A `name = ...` item.
  fn parse_assign(&mut self, name: Ident) -> Nested {
    let tokens = self.collect_tail(TokenStream::new());

    Nested::Named(name, NestedValue::Assign(tokens))
  }

  /// A `name "literal"` item.
  fn parse_literal(&mut self, name: Ident, lit: Literal) -> Nested {
    // TODO: Error if there are any tokens following
    drop(self.collect_tail(TokenStream::new()));

    Nested::Named(name, NestedValue::Literal(lit))
  }

  /// A `keyword name = ...` item.
  fn parse_keyword(&mut self, keyword: Ident, name: Ident) -> Nested {
    // Any token other than `=` after the name makes the whole item unexpected.
    let unexpected = expect_punct(self.next_tt(), '=');
    let is_unexpected = unexpected.is_some();
    let tail = self.collect_tail(unexpected.into_iter().collect::<TokenStream>());

    if is_unexpected {
      Nested::Unexpected(tail)
    } else {
      Nested::Named(keyword, NestedValue::KeywordAssign(name, tail))
    }
  }
}

impl Iterator for AttributeParser {
  type Item = Nested;

  fn next(&mut self) -> Option<Nested> {
    let first = self.inner.next()?;

    let TokenTree::Ident(name) = first else {
      let stream = self.collect_tail(first);

      return Some(Nested::Unnamed(stream.into_iter().collect()));
    };

    match self.next_tt() {
      Some(ref tt) if is_punct(tt, '=') => Some(self.parse_assign(name)),
      Some(TokenTree::Literal(lit)) => Some(self.parse_literal(name, lit)),
      Some(TokenTree::Group(group)) => Some(Nested::Named(name, NestedValue::Group(group.stream()))),
      Some(TokenTree::Ident(next)) => Some(self.parse_keyword(name, next)),
      Some(next @ TokenTree::Punct(_)) => Some(self.parse_unnamed(name, next)),
      None => Some(Nested::Unnamed(quote!(#name))),
    }
  }
}
