//! The `ignore(...)` option of a definition.

use proc_macro2::Ident;
use proc_macro2::TokenStream;
use proc_macro2::TokenTree;

use super::Parser;
use crate::derive::util::is_punct;

/// Flags enabled by `ignore(...)`.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct IgnoreFlags {
  /// `ignore(case)`: match without regard to letter case.
  pub(super) ignore_case: bool,
}

impl IgnoreFlags {
  /// Parses an identifier and enables it for `self`.
  ///
  /// Valid inputs are (that produces `true`):
  /// * `"case"`
  ///
  /// An error causes this function to return `false` and emits an error to
  /// the given `Parser`.
  fn parse_ident(&mut self, ident: &Ident, parser: &mut Parser) -> bool {
    match ident.to_string().as_str() {
      "case" => {
        self.ignore_case = true;
        true
      }
      "ascii_case" => {
        parser.err("The flag \"ascii_case\" is no longer supported", ident.span());
        false
      }
      unknown => {
        parser.err(format!("Unknown flag: {unknown}\n\nExpected one of: case"), ident.span());
        false
      }
    }
  }

  /// Enable each flag in `tokens`, the comma-separated contents of the `name(...)` group.
  pub(super) fn parse_group(&mut self, name: &Ident, tokens: TokenStream, parser: &mut Parser) {
    let mut token_iter = tokens.into_iter();
    let mut found_flag = false;

    loop {
      let flag = match token_iter.next() {
        Some(TokenTree::Ident(ident)) => ident,
        None if found_flag => return,
        Some(TokenTree::Group(_) | TokenTree::Punct(_) | TokenTree::Literal(_)) | None => {
          parser.err("Invalid ignore flag\n\nExpected one of: case", name.span());
          return;
        }
      };
      if !self.parse_ident(&flag, parser) {
        return;
      }
      found_flag = true;

      match token_iter.next() {
        Some(ref separator) if is_punct(separator, ',') => {}
        None => return,
        Some(unexpected_tt) => {
          parser.err(
            format!("Unexpected token: \"{}\"", unexpected_tt.to_string().escape_debug()),
            unexpected_tt.span(),
          );
          return;
        }
      }
    }
  }
}
