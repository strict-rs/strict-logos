use proc_macro2::Span;
use proc_macro2::TokenStream;
use syn::Ident;
use syn::Type;
use syn::spanned::Spanned;

use crate::leaf::Callback;
use crate::parser::Parser;
use crate::parser::nested::NestedValue;

pub(super) const INVALID_ERROR_TYPE: &str = "Expected a Rust type in #[logos(error = Type)] or #[logos(error(Type, ...))]";

pub struct ErrorType {
  pub ty:       Type,
  pub callback: Option<Callback>,
}

impl Default for ErrorType {
  fn default() -> Self {
    ErrorType {
      ty:       syn::parse_quote!(()),
      callback: None,
    }
  }
}

impl ErrorType {
  pub fn new(ty: Type) -> Self {
    Self {
      ty,
      callback: None,
    }
  }

  pub fn parse(tokens: TokenStream) -> syn::Result<Self> {
    syn::parse2(tokens).map(Self::new)
  }

  pub fn named_attr(&mut self, name: Ident, value: NestedValue, parser: &mut Parser) {
    match (name.to_string().as_str(), value) {
      ("callback", NestedValue::Assign(tokens)) => {
        let span = tokens.span();
        let callback = match parser.parse_callback(tokens) {
          Some(callback) => callback,
          None => {
            parser.err("Not a valid callback", span);
            return;
          }
        };

        if let Some(previous) = self.callback.replace(callback) {
          parser
            .err("Callback has been already set", span.join(name.span()).unwrap())
            .err("Previous callback set here", previous.span());
        }
      }
      ("callback", _) => {
        parser.err("Expected: callback = ...", name.span());
      }
      (unknown, _) => {
        parser.err(
          format!(
            "\
                        Unknown nested attribute: {unknown}\n\nExpected one of: callback"
          ),
          name.span(),
        );
      }
    }
  }

  pub fn span(&self) -> Span {
    self.ty.span()
  }
}
