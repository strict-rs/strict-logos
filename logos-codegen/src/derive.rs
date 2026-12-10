//! Reading an enum, building its state machine and generating its `Logos` implementation.

/// Output of the `debug` feature.
#[macro_use]
mod macros;

/// Diagnostics collected while deriving `Logos`.
mod error;
/// Rendering of the graph as Graphviz DOT and Mermaid diagrams.
#[cfg(any(feature = "debug", test))]
mod export;
/// Code generation from the state machine graph.
mod generator;
/// The state machine graph built from the leaves.
mod graph;
/// Leaves: the patterns of a lexer with the variants they produce.
mod leaf;
/// Reading the `#[logos]`, `#[token]` and `#[regex]` attributes of an enum.
mod parser;
/// Patterns compiled from `#[token]` and `#[regex]` attributes.
mod pattern;
/// Small token helpers shared by the parser and the generator.
mod util;

use core::mem;

pub use error::GenerateError;
use generator::Generator;
use graph::Graph;
use graph::GraphError;
use macros::DebugLog;
use parser::Parser;
use proc_macro2::Span;
use proc_macro2::TokenStream;
use quote::ToTokens as _;
use quote::quote;
use syn::Attribute;
use syn::ItemEnum;
use syn::LitBool;
use syn::Meta;
use syn::Path as SynPath;
use syn::Token;
use syn::parse::Parser as _;
use syn::parse_quote;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned as _;

use crate::derive::error::Errors;
use crate::derive::graph::Config;

/// Name of the attribute holding lexer-wide options.
const LOGOS_ATTR: &str = "logos";
/// Name of the attribute that marked the error variant before Logos 0.13.
const ERROR_ATTR: &str = "error";
/// Name of the attribute for literal tokens.
const TOKEN_ATTR: &str = "token";
/// Name of the attribute for regex tokens.
const REGEX_ATTR: &str = "regex";

/// Generate a `Logos` implementation for the given enum, provided as a stream of Rust tokens.
///
/// # Errors
///
/// Returns a [`GenerateError`] when the input is not an enum or its attributes describe an invalid
/// lexer. Its [`GenerateError::into_compile_errors`] tokens report each problem at its span.
#[allow(
  clippy::single_call_fn,
  reason = "the crate's entry point is called by logos-derive and logos-cli, so within this crate only its tests call it"
)]
pub fn generate(input: TokenStream) -> Result<TokenStream, GenerateError> {
  let mut log = DebugLog::default();
  debug!(log, "Reading input token streams");

  let mut enum_item: ItemEnum = syn::parse2(input)?;
  let item_span = enum_item.span();
  let name = &enum_item.ident;

  let mut parser = Parser::default();
  for param in enum_item.generics.params {
    parser.parse_generic(param);
  }
  for attr in &mut enum_item.attrs {
    parser.try_parse_logos(attr);
  }

  debug!(log, "Compiling subpatterns, skips and enum variants into leaves");
  let utf8_mode = parser.utf8_mode.as_ref().is_none_or(LitBool::value);
  let pats = parser.leaves(&mut enum_item.variants, utf8_mode);

  debug!(log, "Parsing additional options (extras, utf8, ...)");
  let (error_type, error_callback) = parser.take_error_type();
  let extras = parser.extras.take();

  let source = if utf8_mode {
    quote!(::core::primitive::str)
  } else {
    quote!([::core::primitive::u8])
  };
  let logos_path = parser.logos_path.take().unwrap_or_else(|| parse_quote!(::logos));

  parser.validate_type_params();
  let generics = parser.generics();
  let this = quote!(#name #generics);
  let lt_bounds = parser.lifetime_bounds();
  let src_lt = parser.source_lifetime();

  let impl_logos = |body| {
    quote! {
        #[automatically_derived]
        impl #lt_bounds #logos_path::Logos<#src_lt> for #this {
            type Error = #error_type;

            type Extras = #extras;

            type Source = #source;

            fn lex(lex: &mut #logos_path::Lexer<#src_lt, Self>)
                -> ::core::option::Option<::core::result::Result<Self, <Self as #logos_path::Logos<#src_lt>>::Error>> {
                #body
            }
        }
    }
  };

  for (leaf_id, leaf) in pats.iter().enumerate() {
    debug!(log, "Generated leaf {leaf_id}: {leaf} (priority: {})", leaf.priority);
  }

  debug!(log, "Generating graph from leaves");
  let graph = Graph::new(pats, Config {
    utf8_mode,
  })
  .map_err(|msg| {
    let mut errors = Errors::default();
    errors.err(msg, item_span);
    errors.into_error(impl_logos)
  })?;

  debug!(log, "Generated Automaton:\n{}", graph.dfa_display());
  debug!(log, "Generated Graph:\n{graph}");
  debug!(log, "Root node: {}", graph.root().snake_case());

  #[cfg(feature = "debug")]
  export_graphs(&mut parser, &mut log, name, &graph, item_span);

  debug!(log, "Checking if any two tokens have the same priority");
  report_graph_errors(&graph, &mut parser, item_span);

  if let Some(failure) = log.into_failure() {
    parser.err(format!("Failed to write debug output: {failure}"), item_span);
  }
  mem::take(&mut parser.errors).into_result(impl_logos)?;

  let config = generator::Config {
    use_state_machine_codegen: cfg!(feature = "state_machine_codegen"),
  };
  let mut generator = Generator::new(config, name, &this, &src_lt, &lt_bounds, &graph, error_callback.as_ref());

  let body = generator.generate();
  Ok(impl_logos(quote! {
      use #logos_path::internal::{
          LexerInternal,
          CallbackRetVal,
          CallbackResult,
          SkipRetVal,
          SkipResult,
      };
      use ::core::result::Result as _Result;
      use ::core::option::Option as _Option;
      use #logos_path::Lexer as _Lexer;
      use #logos_path::Logos;

      #body
  }))
}

/// Write the diagrams of `graph` to the `#[logos(export_dir = ...)]` path, if one was given,
/// recording a diagnostic at `span` when they cannot be written.
#[cfg(feature = "debug")]
#[allow(
  clippy::single_call_fn,
  reason = "the `export_dir` option takes effect only in debug builds, where `generate` calls this once"
)]
fn export_graphs(parser: &mut Parser, log: &mut DebugLog, name: &syn::Ident, graph: &Graph, span: Span) {
  let Some(export_path) = parser.export_path.take() else {
    return;
  };
  debug!(log, "Exporting graphs");
  let lower_name = name.to_string().to_lowercase();

  if let Err(err) = export::generate_graphs(&export_path, &lower_name, graph) {
    parser.err(format!("Failed to export graphs: {err}"), span);
  }
}

/// Record a diagnostic for each ambiguity, missing start state and empty match in `graph`.
#[allow(
  clippy::single_call_fn,
  reason = "turning graph construction errors into spanned messages is one named step of `generate` between export and the error check"
)]
fn report_graph_errors(graph: &Graph, parser: &mut Parser, item_span: Span) {
  for error in graph.errors() {
    match *error {
      GraphError::Disambiguation(ref matching) => {
        let leaves = matching
          .iter()
          .filter_map(|&leaf_id| graph.get_leaf(leaf_id).map(|leaf| (leaf_id, leaf)))
          .collect::<Vec<_>>();
        for &(leaf_id, leaf) in &leaves {
          let others = leaves
            .iter()
            .filter(|&&(other_id, _)| other_id != leaf_id)
            .map(|&(_, other)| format!("  {other}"))
            .collect::<Vec<_>>()
            .join("\n");

          parser.err(
            format!(
              concat!(
                "The pattern {} can match simultaneously with the following variants:\n",
                "{}\n",
                "\n",
                "(all at the priority {})"
              ),
              leaf, others, leaf.priority
            ),
            leaf.span,
          );
        }
      }
      GraphError::NoUniversalStart => {
        parser.err(
          concat!(
            "The state machine implementing this lexer is missing a universal start state,",
            "which is unsupported by logos. This is most likely do to a lookbehind assertion ",
            "at the start of the regex."
          ),
          item_span,
        );
      }
      GraphError::EmptyMatch(leaf_id) => {
        if let Some(leaf) = graph.get_leaf(leaf_id) {
          parser.err(
            format!("The pattern {leaf} can match the empty string, which is unsupported by logos."),
            leaf.span,
          );
        }
      }
    }
  }
}

/// Strip all logos attributes from the given enum, allowing it to be used in code without
/// `logos-derive` present.
///
/// # Errors
///
/// Returns the parse error when the input is not an enum.
pub fn strip_attributes(input: TokenStream) -> Result<TokenStream, syn::Error> {
  let mut enum_item: ItemEnum = syn::parse2(input)?;

  strip_attrs_from_vec(&mut enum_item.attrs);
  enum_item.attrs.retain_mut(strip_logos_from_derive);

  for variant in &mut enum_item.variants {
    strip_attrs_from_vec(&mut variant.attrs);
    for field in &mut variant.fields {
      strip_attrs_from_vec(&mut field.attrs);
    }
  }

  Ok(enum_item.to_token_stream())
}

/// Remove the `logos`, `token` and `regex` attributes from `attrs`.
fn strip_attrs_from_vec(attrs: &mut Vec<Attribute>) {
  attrs.retain(|attr| !(attr.path().is_ident(LOGOS_ATTR) || attr.path().is_ident(TOKEN_ATTR) || attr.path().is_ident(REGEX_ATTR)));
}

/// Remove `Logos` from a `derive` attribute; returns whether the attribute should be kept.
#[allow(
  clippy::single_call_fn,
  reason = "rewriting the derive list is the one stripping step that edits an attribute in place instead of removing it"
)]
fn strip_logos_from_derive(attr: &mut Attribute) -> bool {
  let Meta::List(ref mut meta) = attr.meta else {
    return true;
  };
  if !meta.path.is_ident("derive") {
    return true;
  }

  let parser = Punctuated::<SynPath, Token![,]>::parse_terminated;
  let Ok(paths) = parser.parse2(meta.tokens.clone()) else {
    return true;
  };
  let retained = paths
    .into_iter()
    .filter(|path| path.segments.last().is_none_or(|segment| segment.ident != "Logos"))
    .collect::<Punctuated<SynPath, Token![,]>>();

  if retained.is_empty() {
    return false;
  }

  meta.tokens = retained.into_token_stream();
  true
}

#[cfg(test)]
mod tests {
  use proc_macro2::TokenStream;
  use quote::ToTokens as _;
  use quote::quote;
  use strict_test_support::ComparisonFailure;
  use strict_test_support::ensure_eq;
  use syn::Attribute;
  use syn::ItemEnum;
  use syn::Meta;
  use syn::Path as SynPath;
  use syn::Token;
  use syn::parse::Parser as _;
  use syn::punctuated::Punctuated;

  use super::generate;
  use super::strip_attributes;

  /// Result of comparing two values of the same type.
  type Compared<T> = Result<(), Box<ComparisonFailure<T, T>>>;

  /// Outcome of stripping attributes, with parse failures rendered as text.
  type Stripped<T> = Result<T, String>;

  /// Strip `input` and parse the result back into an enum.
  fn stripped_item(input: TokenStream) -> Stripped<ItemEnum> {
    strip_attributes(input).and_then(syn::parse2).map_err(|error| error.to_string())
  }

  /// Names of `attrs`.
  fn attr_names(attrs: &[Attribute]) -> Vec<String> {
    attrs.iter().map(|attr| attr.path().to_token_stream().to_string()).collect()
  }

  #[test]
  fn strip_attributes_removes_unqualified_and_qualified_logos_derives() -> Compared<Stripped<Option<Vec<String>>>> {
    let item = stripped_item(quote! {
      #[derive(Clone, Logos, logos::Logos, marker::Keep)]
      enum Token { Unit }
    });

    // The paths named by the first `derive` attribute.
    let derive_paths = item.map(|parsed| {
      let derive = parsed.attrs.iter().find_map(|attr| match attr.meta {
        Meta::List(ref meta) if meta.path.is_ident("derive") => Some(meta),
        Meta::List(_) | Meta::Path(_) | Meta::NameValue(_) => None,
      })?;
      let parser = Punctuated::<SynPath, Token![,]>::parse_terminated;
      let paths = parser.parse2(derive.tokens.clone()).ok()?;
      Some(
        paths
          .into_iter()
          .map(|path| path.into_token_stream().to_string())
          .collect::<Vec<_>>(),
      )
    });

    ensure_eq(
      derive_paths,
      Ok(Some(vec!["Clone".to_owned(), "marker :: Keep".to_owned()])),
      "both Logos derives are removed and the other derives keep their order",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn strip_attributes_drops_a_logos_only_derive_attribute() -> Compared<Stripped<Vec<String>>> {
    let item = stripped_item(quote! {
      #[derive(Logos, logos::Logos)]
      #[repr(u8)]
      enum Token { Unit }
    });

    ensure_eq(
      item.map(|parsed| attr_names(&parsed.attrs)),
      Ok(vec!["repr".to_owned()]),
      "a derive attribute naming only Logos is removed and other attributes stay",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Attribute names on the enum, on each variant and on each field.
  type AttributeLayout = (Vec<String>, Vec<Vec<String>>, Vec<Vec<String>>);

  #[test]
  fn strip_attributes_preserves_unrelated_enum_variant_and_field_attributes() -> Compared<Stripped<AttributeLayout>> {
    let item = stripped_item(quote! {
      #[doc = "enum"]
      #[logos(skip r"[ ]+")]
      enum Token {
        #[doc = "variant"]
        #[token("unit")]
        Unit,
        #[regex("value")]
        Value(#[doc = "field"] u8),
      }
    });

    ensure_eq(
      item.map(|parsed| {
        (
          attr_names(&parsed.attrs),
          parsed.variants.iter().map(|variant| attr_names(&variant.attrs)).collect(),
          parsed
            .variants
            .iter()
            .flat_map(|variant| &variant.fields)
            .map(|field| attr_names(&field.attrs))
            .collect(),
        )
      }),
      Ok((vec!["doc".to_owned()], vec![vec!["doc".to_owned()], vec![]], vec![vec![
        "doc".to_owned(),
      ]])),
      "only logos, token and regex attributes are removed",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn strip_attributes_preserves_unparseable_derive_tokens() -> Compared<Stripped<Option<String>>> {
    let item = stripped_item(quote! {
      #[derive(Debug + Clone)]
      enum Token { Unit }
    });

    ensure_eq(
      item.map(|parsed| {
        parsed.attrs.first().and_then(|attr| match attr.meta {
          Meta::List(ref derive) => Some(derive.tokens.to_string()),
          Meta::Path(_) | Meta::NameValue(_) => None,
        })
      }),
      Ok(Some("Debug + Clone".to_owned())),
      "derive tokens that are not a path list are kept unchanged",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn strip_attributes_rejects_input_that_is_not_an_enum() -> Compared<bool> {
    ensure_eq(
      strip_attributes(quote!(
        struct Token;
      ))
      .is_err(),
      true,
      "a struct is rejected with a parse error",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Whether generation failed, and its messages.
  type Generated = (bool, Vec<String>);

  /// Generate a lexer for `input` and keep whether it failed with the error messages.
  fn generated(input: TokenStream) -> Generated {
    match generate(input) {
      Ok(_) => (false, Vec::new()),
      Err(error) => (true, error.messages().to_vec()),
    }
  }

  #[test]
  fn generate_rejects_input_that_is_not_an_enum() -> Compared<bool> {
    ensure_eq(
      generated(quote!(
        struct Token;
      ))
      .0,
      true,
      "a struct is rejected instead of panicking",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn generate_reports_a_variant_with_empty_parentheses() -> Compared<Generated> {
    ensure_eq(
      generated(quote! {
        enum Token {
          #[token("a")]
          Empty(),
        }
      }),
      (true, vec![
        "Logos currently only supports variants with one field, found 0".to_owned(),
      ]),
      "a variant without fields in parentheses is a diagnostic instead of a panic",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn generate_accepts_a_valid_enum() -> Compared<Generated> {
    ensure_eq(
      generated(quote! {
        enum Token {
          #[token("a")]
          A,
        }
      }),
      (false, Vec::new()),
      "a valid enum generates an implementation",
    )
    .map(drop)
    .map_err(Box::new)
  }
}
