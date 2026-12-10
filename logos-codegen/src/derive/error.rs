//! Diagnostics collected while deriving `Logos`.

use std::borrow::Cow;

use proc_macro2::Span;
use proc_macro2::TokenStream;
use quote::ToTokens;
use quote::TokenStreamExt as _;
use quote::quote;
use quote::quote_spanned;

/// Errors found while deriving `Logos`.
///
/// [`GenerateError::into_compile_errors`] returns the tokens a derive macro emits: a `Logos`
/// implementation, when the enum could be read, whose body reports every error with
/// `compile_error!`.
#[derive(Debug, thiserror::Error)]
#[error("{}", messages.join("\n"))]
pub struct GenerateError {
  /// Messages of the errors, in the order they were found.
  messages:       Vec<String>,
  /// Tokens that report the errors with `compile_error!`.
  compile_errors: TokenStream,
}

impl GenerateError {
  /// Messages of the errors, in the order they were found.
  #[must_use]
  pub fn messages(&self) -> &[String] {
    &self.messages
  }

  /// Tokens that report the errors with `compile_error!`, for a derive macro to emit.
  #[must_use]
  pub fn into_compile_errors(self) -> TokenStream {
    self.compile_errors
  }
}

impl From<syn::Error> for GenerateError {
  fn from(error: syn::Error) -> Self {
    Self {
      messages:       (&error).into_iter().map(|part| part.to_string()).collect(),
      compile_errors: error.to_compile_error(),
    }
  }
}

/// Diagnostics collected while reading and compiling an enum.
#[derive(Default)]
pub(super) struct Errors {
  /// Errors in the order they were found.
  collected: Vec<SpannedError>,
}

impl Errors {
  /// Record `message` at `span`.
  pub(super) fn err<M>(&mut self, message: M, span: Span)
  where
    M: Into<Cow<'static, str>>,
  {
    self.collected.push(SpannedError {
      message: message.into(),
      span,
    });
  }

  /// Record `message` at `span`, and `previous_message` at the `previous` definition it conflicts
  /// with.
  pub(super) fn conflict<M>(&mut self, message: M, span: Span, previous_message: &'static str, previous: Span)
  where
    M: Into<Cow<'static, str>>,
  {
    self.err(message, span);
    self.err(previous_message, previous);
  }

  /// The body of a `lex` function that reports every collected error with `compile_error!`, or
  /// `None` when nothing was collected.
  pub(super) fn render(&self) -> Option<TokenStream> {
    if self.collected.is_empty() {
      return None;
    }
    let errors = &self.collected;
    // Each of the SpannedErrors get rendered into a compile_error!()
    // invocation (see ToTokens implementation below).
    Some(quote! {
        fn _logos_derive_compile_errors() {
            #(#errors)*
        }

        ::core::option::Option::None
    })
  }

  /// A [`GenerateError`] whose tokens are `implement` applied to the rendered errors.
  pub(super) fn into_error<F>(self, implement: F) -> GenerateError
  where
    F: FnOnce(TokenStream) -> TokenStream,
  {
    let body = self.render().unwrap_or_default();
    GenerateError {
      messages:       self.collected.into_iter().map(|error| error.message.into_owned()).collect(),
      compile_errors: implement(body),
    }
  }

  /// `Ok` when nothing was collected, otherwise the [`GenerateError`] from [`Errors::into_error`].
  pub(super) fn into_result<F>(self, implement: F) -> Result<(), GenerateError>
  where
    F: FnOnce(TokenStream) -> TokenStream,
  {
    if self.collected.is_empty() {
      Ok(())
    } else {
      Err(self.into_error(implement))
    }
  }
}

/// A message attached to the span of the input it concerns.
#[derive(Debug)]
pub(super) struct SpannedError {
  /// What is wrong.
  message: Cow<'static, str>,
  /// Where it is wrong.
  span:    Span,
}

impl ToTokens for SpannedError {
  fn to_tokens(&self, tokens: &mut TokenStream) {
    let message = &*self.message;

    tokens.append_all(quote_spanned!(self.span => {
        ::core::compile_error!(#message);
    }));
  }
}
