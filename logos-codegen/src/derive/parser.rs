//! Reading the `#[logos]`, `#[token]` and `#[regex]` attributes of an enum.

use std::borrow::Cow;
use std::mem;
use std::ops::ControlFlow;

use proc_macro2::Span;
use proc_macro2::TokenStream;
use proc_macro2::TokenTree;
use quote::quote;
use syn::Attribute;
use syn::GenericParam;
use syn::Ident;
use syn::Lit;
use syn::LitBool;
use syn::Meta;
use syn::Token;
use syn::Type;
use syn::Variant;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned as _;

use crate::derive::LOGOS_ATTR;
use crate::derive::error::Errors;
use crate::derive::leaf::Callback;
use crate::derive::leaf::InlineCallback;
use crate::derive::leaf::Leaf;
use crate::derive::util::MaybeVoid;
use crate::derive::util::expect_punct;

mod definition;
mod error_type;
mod ignore_flags;
mod leaves;
mod nested;
mod subpattern;
mod type_params;

use self::definition::Definition;
use self::definition::Literal;
use self::error_type::ErrorType;
use self::error_type::INVALID_ERROR_TYPE;
use self::nested::AttributeParser;
use self::nested::Nested;
use self::nested::NestedValue;
use self::subpattern::Subpatterns;
use self::type_params::TypeParams;

/// Message for a positional argument after the first one.
const EXPECTED_NAMED_ARGUMENT: &str =
  "Expected a named argument at this position\n\nhint: If you are trying to define a callback here use: callback = ...";

/// Options and diagnostics collected from the attributes of an enum.
#[derive(Default)]
pub(super) struct Parser {
  /// Diagnostics for every invalid attribute.
  pub(super) errors:      Errors,
  /// The `#[logos(utf8 = ...)]` option.
  pub(super) utf8_mode:   Option<LitBool>,
  /// The `#[logos(skip ...)]` definitions.
  skips:                  Vec<Definition>,
  /// The `#[logos(extras = ...)]` type.
  pub(super) extras:      MaybeVoid,
  /// The `#[logos(subpattern name = ...)]` definitions, in order.
  subpatterns:            Vec<(Ident, Literal)>,
  /// The `#[logos(error = ...)]` type and callback.
  error_type:             Option<ErrorType>,
  /// The `#[logos(crate = ...)]` path.
  pub(super) logos_path:  Option<TokenStream>,
  /// The `#[logos(export_dir = ...)]` path.
  pub(super) export_path: Option<String>,
  /// The generic parameters and their `#[logos(type ...)]` substitutions.
  types:                  TypeParams,
}

impl Parser {
  /// Record a generic parameter of the enum.
  pub(super) fn parse_generic(&mut self, param: GenericParam) {
    match param {
      GenericParam::Lifetime(lt) => {
        self.types.add_lifetime(lt);
      }
      GenericParam::Type(ty) => {
        self.types.add_type(ty.ident);
      }
      GenericParam::Const(const_param) => {
        self.err("Logos doesn't support const generics.", const_param.span());
      }
    }
  }

  /// Report generic parameters that cannot be resolved to concrete types.
  pub(super) fn validate_type_params(&mut self) {
    self.types.validate(&mut self.errors);
  }

  /// The generic arguments of the `Logos` implementation.
  pub(super) fn generics(&self) -> Option<TokenStream> {
    self.types.generics()
  }

  /// The lifetime parameters of the `Logos` implementation.
  pub(super) fn lifetime_bounds(&self) -> TokenStream {
    self.types.lifetime_bounds()
  }

  /// The lifetime of the source.
  pub(super) fn source_lifetime(&self) -> TokenStream {
    self.types.source_lifetime()
  }

  /// The error type and its callback; `()` without a callback when none was declared.
  pub(super) fn take_error_type(&mut self) -> (Type, Option<Callback>) {
    let ErrorType {
      ty,
      callback,
    } = self.error_type.take().unwrap_or_default();
    (ty, callback)
  }

  /// Compile the skip patterns and the `#[token]` and `#[regex]` attributes of `variants` into
  /// leaves, recording a diagnostic for each invalid definition and, in UTF-8 mode, for each
  /// pattern that can match invalid UTF-8.
  pub(super) fn leaves(&mut self, variants: &mut Punctuated<Variant, Token![,]>, utf8_mode: bool) -> Vec<Leaf> {
    let subpatterns = Subpatterns::new(&self.subpatterns, utf8_mode, &mut self.errors);
    let skips = mem::take(&mut self.skips);
    let mut pats = leaves::skip_leaves(self, skips, &subpatterns);

    for variant in variants {
      let kind = leaves::variant_kind(self, variant);
      leaves::variant_leaves(self, &subpatterns, &kind, &mut variant.attrs, &mut pats);
    }

    if utf8_mode {
      leaves::check_utf8(self, &pats);
    }
    pats
  }

  /// The nested items of a list attribute, leaving the attribute's tokens empty.
  fn parse_attr(attr: &mut Attribute) -> Option<AttributeParser> {
    match attr.meta {
      Meta::List(ref mut list) => Some(AttributeParser::new(mem::take(&mut list.tokens))),
      Meta::Path(_) | Meta::NameValue(_) => None,
    }
  }

  /// Try to parse the main `#[logos(...)]`, does nothing if
  /// the attribute's name isn't `logos`.
  pub(super) fn try_parse_logos(&mut self, attr: &mut Attribute) {
    if !attr.path().is_ident(LOGOS_ATTR) {
      return;
    }

    let Some(items) = Self::parse_attr(attr) else {
      self.err("Expected #[logos(...)]", attr.span());
      return;
    };

    for nested in items {
      let (name, setting) = match nested {
        Nested::Named(name, setting) => (name, setting),
        Nested::Unexpected(tokens) | Nested::Unnamed(tokens) => {
          self.err("Invalid nested attribute", tokens.span());
          continue;
        }
      };
      if self.logos_option(&name, setting).is_break() {
        return;
      }
    }
  }

  /// Apply the `#[logos(name ...)]` option; breaks when the rest of the attribute is skipped.
  fn logos_option(&mut self, name: &Ident, setting: NestedValue) -> ControlFlow<()> {
    let span = name.span();

    match (name.to_string().as_str(), setting) {
      ("crate", NestedValue::Assign(logos_path)) => self.logos_path = Some(logos_path),
      ("crate", _) => self.err("Expected: #[logos(crate = path::to::logos)]", span),
      ("error", NestedValue::Assign(tokens)) => return self.assigned_error_type(tokens),
      ("error", NestedValue::Group(tokens)) => return self.grouped_error_type(tokens),
      ("error", _) => self.err("Expected: #[logos(error = SomeType)] or #[logos(error(SomeType[, callback))]", span),
      ("export_dir", NestedValue::Assign(tokens)) => self.export_dir(tokens),
      ("export_dir", _) => self.err("Expected #[logos(export_dir = \"path/to/export/dir\")]", span),
      ("extras", NestedValue::Assign(tokens)) => {
        let extras_span = tokens.span();
        if let MaybeVoid::Some(previous) = self.extras.replace(tokens) {
          self.errors.conflict(
            "Extras can be defined only once",
            extras_span,
            "Previous definition here",
            previous.span(),
          );
        }
      }
      ("extras", _) => self.err("Expected: #[logos(extras = SomeType)]", span),
      ("skip", NestedValue::Literal(lit)) => {
        if let Some(literal) = self.parse_literal(Lit::new(lit)) {
          self.skips.push(Definition::new(literal));
        }
      }
      ("skip", NestedValue::Group(tokens)) => {
        let token_span = tokens.span();
        match self.parse_definition(AttributeParser::new(tokens)) {
          Some(skip) => self.skips.push(skip),
          None => self.err(
            "Expected #[logos(skip(\"regex literal\"[, [callback = ] callback, priority = priority]))]",
            token_span,
          ),
        }
      }
      ("skip", _) => self.err("Expected: #[logos(skip \"regex literal\")] or #[logos(skip(...))]", span),
      ("source", _) => self.err("The `source` attribute is deprecated. Use the `utf8` attribute instead", span),
      ("subpattern", NestedValue::KeywordAssign(subpattern, tokens)) => match syn::parse2::<Literal>(tokens) {
        Ok(lit) => self.subpatterns.push((subpattern, lit)),
        Err(error) => self.err(error.to_string(), error.span()),
      },
      ("subpattern", _) => self.err(r#"Expected: #[logos(subpattern name = r"regex")]"#, span),
      ("type", NestedValue::KeywordAssign(generic, ty)) => self.types.set_type(&generic, ty, &mut self.errors),
      ("type", _) => self.err("Expected: #[logos(type T = SomeType)]", span),
      ("utf8", NestedValue::Assign(tokens)) => self.utf8(tokens),
      ("utf8", _) => self.err("Expected: #[logos(utf8 = true)]", span),
      ("lifetime", NestedValue::Assign(tokens)) => {
        if let Some(previous) = self.types.source_lifetime_span() {
          self.errors.conflict(
            "Lifetime can be defined only once",
            tokens.span(),
            "Previous definition here",
            previous,
          );
        }
        self.types.set_source_lifetime(tokens, &mut self.errors);
      }
      ("lifetime", _) => self.err("Expected: #[logos(lifetime = 'some_lifetime)]", span),
      (unknown, _) => self.err(format!("Unknown nested attribute #[logos({unknown})]"), span),
    }

    ControlFlow::Continue(())
  }

  /// Apply `#[logos(error = Type)]`; breaks when the type is invalid.
  fn assigned_error_type(&mut self, tokens: TokenStream) -> ControlFlow<()> {
    let span = tokens.span();
    let Ok(error_type) = syn::parse2(tokens).map(ErrorType::new) else {
      self.err(INVALID_ERROR_TYPE, span);
      return ControlFlow::Break(());
    };
    self.install_error_type(error_type, span);
    ControlFlow::Continue(())
  }

  /// Apply `#[logos(error(Type, ...))]`; breaks when the type is invalid.
  fn grouped_error_type(&mut self, tokens: TokenStream) -> ControlFlow<()> {
    let span = tokens.span();
    let mut nested = AttributeParser::new(tokens);
    let Some(Ok(ty)) = nested.parsed::<Type>() else {
      self.err(INVALID_ERROR_TYPE, span);
      return ControlFlow::Break(());
    };
    let mut error_type = ErrorType::new(ty);

    for (position, next) in nested.enumerate() {
      match next {
        Nested::Unexpected(unexpected) => self.err("Unexpected token in attribute", unexpected.span()),
        Nested::Unnamed(callback) if position == 0 => error_type.callback = self.parse_callback(callback),
        Nested::Unnamed(unnamed) => self.err(EXPECTED_NAMED_ARGUMENT, unnamed.span()),
        Nested::Named(name, setting) => error_type.named_attr(&name, setting, self),
      }
    }

    self.install_error_type(error_type, span);
    ControlFlow::Continue(())
  }

  /// Use `error_type`, defined at `span`, reporting an earlier definition.
  fn install_error_type(&mut self, error_type: ErrorType, span: Span) {
    if let Some(previous) = self.error_type.replace(error_type) {
      self.errors.conflict(
        "Error type can be defined only once",
        span,
        "Previous definition here",
        previous.span(),
      );
    }
  }

  /// Apply `#[logos(export_dir = "...")]`.
  fn export_dir(&mut self, tokens: TokenStream) {
    let span = tokens.span();

    match syn::parse2::<Literal>(tokens) {
      Ok(Literal::Utf8(path)) => {
        if let Some(previous) = self.export_path.replace(path.value()) {
          self.errors.conflict(
            "Export path can be defined only once",
            span,
            "Previous definition here",
            previous.span(),
          );
        }
      }
      Ok(Literal::Bytes(_)) => self.err("Expected a &str", span),
      Err(error) => self.err(error.to_string(), span),
    }
  }

  /// Apply `#[logos(utf8 = ...)]`.
  fn utf8(&mut self, tokens: TokenStream) {
    let span = tokens.span();

    match syn::parse2::<LitBool>(tokens) {
      Ok(lit) => {
        if let Some(previous) = self.utf8_mode.replace(lit) {
          self.errors.conflict(
            "UTF-8 mode can be defined only once",
            span,
            "Previous definition here",
            previous.span(),
          );
        }
      }
      Err(error) => self.err(format!("Expected a boolean literal: {error}"), span),
    }
  }

  /// The string or byte string `lit`, or `None` after reporting any other literal.
  fn parse_literal(&mut self, lit: Lit) -> Option<Literal> {
    match lit {
      Lit::Str(string) => Some(Literal::Utf8(string)),
      Lit::ByteStr(bytes) => Some(Literal::Bytes(bytes)),
      Lit::CStr(_) | Lit::Byte(_) | Lit::Char(_) | Lit::Int(_) | Lit::Float(_) | Lit::Bool(_) | Lit::Verbatim(_) | _ => {
        self.err("Expected a &str or &[u8] slice", lit.span());

        None
      }
    }
  }

  /// Parse attribute definition of a token:
  ///
  /// + `#[token(literal[, callback])]`
  /// + `#[regex(literal[, callback])]`
  fn parse_definition_attr(&mut self, attr: &mut Attribute) -> Option<Definition> {
    let nested = Self::parse_attr(attr)?;

    self.parse_definition(nested)
  }

  /// The definition in `nested`: a literal followed by an optional callback and named options.
  fn parse_definition(&mut self, mut nested: AttributeParser) -> Option<Definition> {
    let literal = match nested.parsed::<Lit>()? {
      Ok(lit) => self.parse_literal(lit)?,
      Err(err) => {
        self.err(err.to_string(), err.span());

        return None;
      }
    };

    let mut def = Definition::new(literal);

    for (position, next) in nested.enumerate() {
      match next {
        Nested::Unexpected(tokens) => self.err("Unexpected token in attribute", tokens.span()),
        Nested::Unnamed(tokens) if position == 0 => def.callback = self.parse_callback(tokens),
        Nested::Unnamed(tokens) => self.err(EXPECTED_NAMED_ARGUMENT, tokens.span()),
        Nested::Named(name, setting) => def.named_attr(&name, setting, self),
      }
    }

    Some(def)
  }

  /// A callback given as a path or as a closure with one parameter.
  fn parse_callback(&mut self, tokens: TokenStream) -> Option<Callback> {
    let span = tokens.span();
    let mut token_iter = tokens.into_iter();

    if let Some(tt) = expect_punct(token_iter.next(), '|') {
      let mut label = TokenStream::from(tt);

      label.extend(token_iter);

      return Some(Callback::Label(label));
    }

    let first = token_iter.next();
    let error = expect_punct(token_iter.next(), '|');

    let (None, Some(TokenTree::Ident(arg))) = (error, first) else {
      self.err("Inline callbacks must use closure syntax with exactly one parameter", span);
      return None;
    };

    let body = match token_iter.next() {
      Some(TokenTree::Group(group)) => group.stream(),
      Some(first_token) => {
        let mut body = TokenStream::from(first_token);

        body.extend(token_iter);
        body
      }
      None => {
        self.err("Callback missing a body", span);
        return None;
      }
    };

    Some(
      InlineCallback {
        arg,
        body,
        span,
      }
      .into(),
    )
  }

  /// Checks if `ty` is a declared generic param, if so replaces it
  /// with a concrete type defined using #[logos(type T = Type)]
  ///
  /// Free lifetimes are then fixed to the source lifetime when it is implicit.
  fn get_type(&self, ty: &mut Type) -> TokenStream {
    self.types.substitute(ty);
    self.types.normalize_source_lifetime(ty);

    quote!(#ty)
  }

  /// Record `message` at `span`.
  pub(super) fn err<M>(&mut self, message: M, span: Span)
  where
    M: Into<Cow<'static, str>>,
  {
    self.errors.err(message, span);
  }
}

#[cfg(test)]
mod tests {
  use quote::ToTokens as _;
  use strict_test_support::ComparisonFailure;
  use strict_test_support::ensure_eq;
  use syn::Attribute;
  use syn::parse_quote;

  use super::INVALID_ERROR_TYPE;
  use super::Parser;

  /// Result of comparing two values of the same type.
  type Compared<T> = Result<(), Box<ComparisonFailure<T, T>>>;

  /// Parse one `#[logos(...)]` attribute.
  fn parse_logos_attribute(mut attr: Attribute) -> Parser {
    let mut parser = Parser::default();
    parser.try_parse_logos(&mut attr);
    parser
  }

  /// The installed error type, whether it has a callback, and the rendered diagnostics.
  type ErrorTypeOutcome = (Option<(String, bool)>, Option<String>);

  /// What `parser` recorded about the error type.
  fn error_type_outcome(parser: &Parser) -> ErrorTypeOutcome {
    (
      parser
        .error_type
        .as_ref()
        .map(|error_type| (error_type.ty.to_token_stream().to_string(), error_type.callback.is_some())),
      parser.errors.render().map(|rendered| rendered.to_string()),
    )
  }

  #[test]
  fn assigned_and_grouped_error_types_share_the_typed_model() -> Compared<[ErrorTypeOutcome; 2]> {
    let assigned = parse_logos_attribute(parse_quote!(#[logos(error = &'static str)]));
    let grouped = parse_logos_attribute(parse_quote!(#[logos(error(Option<E>, callback = make_error))]));

    ensure_eq(
      [error_type_outcome(&assigned), error_type_outcome(&grouped)],
      [
        (Some(("& 'static str".to_owned(), false)), None),
        (Some(("Option < E >".to_owned(), true)), None),
      ],
      "both forms install the type, the grouped form with its callback, and neither reports an error",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Whether a type was installed, whether the diagnostic names the expected Rust type, and
  /// whether it leaks the parser's own message.
  type InvalidOutcome = (bool, bool, bool);

  /// What `parser` recorded about an invalid error type.
  fn invalid_outcome(parser: &Parser) -> InvalidOutcome {
    let rendered = parser.errors.render().map_or_else(String::new, |tokens| tokens.to_string());
    (
      parser.error_type.is_some(),
      rendered.contains(INVALID_ERROR_TYPE),
      rendered.contains("expected one of"),
    )
  }

  #[test]
  fn invalid_error_types_receive_the_owned_diagnostic_and_are_not_installed() -> Compared<[InvalidOutcome; 2]> {
    let assigned = parse_logos_attribute(parse_quote!(#[logos(error = )]));
    let grouped = parse_logos_attribute(parse_quote!(#[logos(error(0))]));

    ensure_eq(
      [invalid_outcome(&assigned), invalid_outcome(&grouped)],
      [(false, true, false), (false, true, false)],
      "an invalid type is not installed and is reported with the Logos message only",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Which expected messages a rendering contains, and the installed type.
  type DuplicateOutcome = (bool, bool, Option<String>);

  #[test]
  fn duplicate_error_types_keep_both_diagnostics_and_the_latest_type() -> Compared<DuplicateOutcome> {
    let mut parser = Parser::default();
    for mut attr in [parse_quote!(#[logos(error = ())]), parse_quote!(#[logos(error = String)])] {
      parser.try_parse_logos(&mut attr);
    }
    let rendered = parser.errors.render().map_or_else(String::new, |tokens| tokens.to_string());

    ensure_eq(
      (
        rendered.contains("Error type can be defined only once"),
        rendered.contains("Previous definition here"),
        parser
          .error_type
          .as_ref()
          .map(|error_type| error_type.ty.to_token_stream().to_string()),
      ),
      (true, true, Some("String".to_owned())),
      "the duplicate and its earlier definition are reported and the latest valid type stays installed",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn invalid_callbacks_keep_their_diagnostics() -> Compared<DuplicateOutcome> {
    let parser = parse_logos_attribute(parse_quote!(#[logos(error((), callback = |_|))]));
    let rendered = parser.errors.render().map_or_else(String::new, |tokens| tokens.to_string());

    ensure_eq(
      (
        rendered.contains("Callback missing a body"),
        rendered.contains("Not a valid callback"),
        parser
          .error_type
          .as_ref()
          .map(|error_type| error_type.ty.to_token_stream().to_string()),
      ),
      (true, true, Some("()".to_owned())),
      "a callback without a body is reported twice and the type stays installed",
    )
    .map(drop)
    .map_err(Box::new)
  }
}
