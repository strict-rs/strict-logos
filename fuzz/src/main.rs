//! Fuzz target for the Logos code generator.
//!
//! Every input becomes the pattern of a `#[regex]` attribute and of a `#[token]` attribute. The
//! generator may reject a pattern, and it must not panic on one.

use afl::fuzz;
use logos_codegen::generate;
use quote::quote;

fn main() {
  fuzz!(|pattern: String| {
    drop(generate(quote! {
      #[derive(Logos)]
      enum Token {
        #[regex(#pattern)]
        Matched,
      }
    }));
    drop(generate(quote! {
      #[derive(Logos)]
      enum Token {
        #[token(#pattern)]
        Matched,
      }
    }));
  });
}
