//! Small token helpers shared by the parser and the generator.

use core::mem;

use proc_macro2::Spacing;
use proc_macro2::Span;
use proc_macro2::TokenStream;
use proc_macro2::TokenTree;
use quote::ToTokens;
use quote::quote;
use syn::Ident;

/// Analog to `Option<TokenStream>`, except when put into the `quote!`
/// macro, `MaybeVoid::Void` will produce `()`
#[derive(Clone, Default)]
pub(super) enum MaybeVoid {
  /// A type.
  Some(TokenStream),
  /// No type, rendered as `()`.
  #[default]
  Void,
}

impl MaybeVoid {
  /// Store `stream` and return the previous value.
  pub(super) const fn replace(&mut self, stream: TokenStream) -> Self {
    mem::replace(self, Self::Some(stream))
  }

  /// Take the value, leaving `Void`.
  pub(super) fn take(&mut self) -> Self {
    mem::take(self)
  }
}

impl ToTokens for MaybeVoid {
  fn to_tokens(&self, out: &mut TokenStream) {
    match *self {
      Self::Some(ref stream) => out.extend(stream.clone()),
      Self::Void => out.extend(quote!(())),
    }
  }

  fn to_token_stream(&self) -> TokenStream {
    match *self {
      Self::Some(ref stream) => stream.clone(),
      Self::Void => quote!(()),
    }
  }

  fn into_token_stream(self) -> TokenStream {
    match self {
      Self::Some(stream) => stream,
      Self::Void => quote!(()),
    }
  }
}

/// Whether `tt` is the punctuation `expect`, not joined to the next token.
pub(super) fn is_punct(tt: &TokenTree, expect: char) -> bool {
  matches!(*tt, TokenTree::Punct(ref punct) if punct.as_char() == expect && punct.spacing() == Spacing::Alone)
}

/// If supplied `tt` is a punct matching a char, returns `None`, else returns `tt`
pub(super) fn expect_punct(tt: Option<TokenTree>, expect: char) -> Option<TokenTree> {
  tt.filter(|tree| !is_punct(tree, expect))
}

/// Conversion of generated names into identifiers.
pub(super) trait ToIdent {
  /// The identifier with this name, spanned at the call site.
  fn to_ident(&self) -> Ident;
}

impl ToIdent for str {
  fn to_ident(&self) -> Ident {
    Ident::new(self, Span::call_site())
  }
}
