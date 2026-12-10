//! The `#[derive(Logos)]` macro. See the [`logos`](https://docs.rs/logos) crate for documentation.

use logos_codegen::GenerateError;
use proc_macro::TokenStream;

/// Derive a `Logos` lexer for an enum.
///
/// When the enum or its attributes are invalid, the expansion reports each error at its span with
/// `compile_error!`.
#[allow(
  clippy::single_call_fn,
  reason = "rustc registers this procedural-macro entry point rather than calling it through Rust source"
)]
#[proc_macro_derive(Logos, attributes(logos, extras, error, end, token, regex))]
pub fn logos(input: TokenStream) -> TokenStream {
  logos_codegen::generate(input.into())
    .unwrap_or_else(GenerateError::into_compile_errors)
    .into()
}
