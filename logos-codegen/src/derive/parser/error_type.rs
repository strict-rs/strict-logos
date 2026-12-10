//! The `#[logos(error = ...)]` option.

use proc_macro2::Span;
use syn::Ident;
use syn::Type;
use syn::spanned::Spanned as _;

use super::Parser;
use super::nested::NestedValue;
use crate::derive::leaf::Callback;

/// Message for an error type that is not a Rust type.
pub(super) const INVALID_ERROR_TYPE: &str = "Expected a Rust type in #[logos(error = Type)] or #[logos(error(Type, ...))]";

/// The error type of a lexer and the callback that builds it.
pub(super) struct ErrorType {
  /// The error type.
  pub(super) ty:       Type,
  /// The callback that builds an error from the lexer.
  pub(super) callback: Option<Callback>,
}

impl Default for ErrorType {
  fn default() -> Self {
    Self::new(syn::parse_quote!(()))
  }
}

impl ErrorType {
  /// The error type `ty` without a callback.
  pub(super) const fn new(ty: Type) -> Self {
    Self {
      ty,
      callback: None,
    }
  }

  /// Apply the named option `name`, reporting invalid values to `parser`.
  pub(super) fn named_attr(&mut self, name: &Ident, setting: NestedValue, parser: &mut Parser) {
    match (name.to_string().as_str(), setting) {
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
      (unknown, _) => parser.err(
        format!("Unknown nested attribute: {unknown}\n\nExpected one of: callback"),
        name.span(),
      ),
    }
  }

  /// Where the error type is written.
  pub(super) fn span(&self) -> Span {
    self.ty.span()
  }
}
