//! Generic parameters of the enum, their `#[logos(type ...)]` substitutions and the source
//! lifetime.

use proc_macro2::Ident;
use proc_macro2::Span;
use proc_macro2::TokenStream;
use quote::quote;
use syn::BoundLifetimes;
use syn::GenericParam;
use syn::Lifetime;
use syn::LifetimeParam;
use syn::Path;
use syn::TraitBound;
use syn::Type;
use syn::TypeFnPtr;
use syn::TypeReference;
use syn::spanned::Spanned as _;
use syn::visit_mut;
use syn::visit_mut::VisitMut;

use crate::derive::error::Errors;

/// Which lifetime the source of the lexer has.
#[derive(Default)]
pub(super) enum SourceLifetime {
  /// Uses 's as the source and fixes all lifetimes to the source
  #[default]
  Implicit,
  /// Generate a fresh lifetime to use as the source
  Fresh(Span),
  /// Use the lifetime from the parameter list matching the provided lifetime
  Named(Lifetime),
}

impl SourceLifetime {
  /// Whether the source lifetime is the implicit `'s`.
  const fn is_implicit(&self) -> bool {
    matches!(*self, Self::Implicit)
  }
}

/// The generic parameters of the enum and how Logos resolves them.
pub(super) struct TypeParams {
  /// The lifetime parameters, in declaration order.
  lifetime_params:     Vec<LifetimeParam>,
  /// A lifetime name that no parameter uses, for a fresh source lifetime.
  fresh_lifetime_name: String,
  /// The lifetime of the source.
  source_lifetime:     SourceLifetime,
  /// The type parameters with the concrete types assigned to them.
  types:               Vec<(Ident, Option<Type>)>,
}

impl Default for TypeParams {
  fn default() -> Self {
    Self {
      lifetime_params:     Vec::default(),
      fresh_lifetime_name: String::from("'s"),
      source_lifetime:     SourceLifetime::default(),
      types:               Vec::default(),
    }
  }
}

impl TypeParams {
  /// Record a lifetime parameter, renaming the fresh source lifetime away from it.
  pub(super) fn add_lifetime(&mut self, param: LifetimeParam) {
    self.lifetime_params.push(param);
    while self
      .lifetime_params
      .iter()
      .any(|existing| existing.lifetime.ident == self.fresh_lifetime_name.trim_start_matches('\''))
    {
      self.fresh_lifetime_name.push('_');
    }
  }

  /// Record a type parameter without a concrete type.
  pub(super) fn add_type(&mut self, param: Ident) {
    self.types.push((param, None));
  }

  /// Assign the concrete type written in `tokens` to the type parameter `param`.
  pub(super) fn set_type(&mut self, param: &Ident, tokens: TokenStream, errors: &mut Errors) {
    let concrete = match syn::parse2::<Type>(tokens) {
      Ok(concrete) => concrete,
      Err(err) => {
        errors.err(err.to_string(), err.span());
        return;
      }
    };

    let Some(slot) = self.types.iter_mut().find(|entry| entry.0 == *param).map(|entry| &mut entry.1) else {
      errors.err(format!("{param} is not a declared type parameter"), param.span());
      return;
    };
    if let Some(previous) = slot.replace(concrete) {
      errors.conflict(
        format!("{param} can only have one type assigned to it"),
        param.span(),
        "Previously assigned here",
        previous.span(),
      );
    }
  }

  /// Use the lifetime written in `source_lifetime`, or a fresh one for `none`.
  pub(super) fn set_source_lifetime(&mut self, source_lifetime: TokenStream, errors: &mut Errors) {
    /// The `none` keyword that asks for a fresh source lifetime.
    mod kw {
      syn::custom_keyword!(none);
    }

    if let Ok(none) = syn::parse2::<kw::none>(source_lifetime.clone()) {
      self.source_lifetime = SourceLifetime::Fresh(none.span());
      return;
    }

    let named = match syn::parse2::<Lifetime>(source_lifetime) {
      Ok(named) => named,
      Err(err) => {
        errors.err(err.to_string(), err.span());
        return;
      }
    };
    if self.lifetime_params.iter().all(|param| param.lifetime != named) {
      let list = self
        .lifetime_params
        .iter()
        .map(|param| format!("`{}`", param.lifetime))
        .collect::<Vec<_>>()
        .join(", ");

      errors.err(
        format!("Lifetime `{named}` not found in parameters\nAvailable lifetimes: {list}"),
        named.span(),
      );
    }
    self.source_lifetime = SourceLifetime::Named(named);
  }

  /// Where an explicit source lifetime was given, if one was.
  pub(super) fn source_lifetime_span(&self) -> Option<Span> {
    match self.source_lifetime {
      SourceLifetime::Implicit => None,
      SourceLifetime::Fresh(span) => Some(span),
      SourceLifetime::Named(ref lifetime) => Some(lifetime.span()),
    }
  }

  /// The concrete type assigned to the type parameter named by `path`, if any.
  fn find(&self, path: &Path) -> Option<&Type> {
    self
      .types
      .iter()
      .find(|entry| path.is_ident(&entry.0))
      .and_then(|entry| entry.1.as_ref())
  }

  /// Report type parameters without a concrete type, and an implicit source lifetime among several
  /// lifetime parameters.
  pub(super) fn validate(&self, errors: &mut Errors) {
    for param in self.types.iter().filter(|entry| entry.1.is_none()).map(|entry| &entry.0) {
      errors.err(
        format!("Generic type parameter without a concrete type\n\nDefine a concrete type Logos can use: #[logos(type {param} = Type)]"),
        param.span(),
      );
    }

    if self.source_lifetime.is_implicit() && self.lifetime_params.len() > 1 {
      for param in &self.lifetime_params {
        errors.err(
          format!(
            "Source lifetime must be explicitly specified when more than one lifetime is present\nUse #[logos(lifetime = {})] to use this \
             lifetime for the source",
            param.lifetime
          ),
          param.span(),
        );
      }
    }
  }

  /// The lifetime of the source.
  pub(super) fn source_lifetime(&self) -> TokenStream {
    match self.source_lifetime {
      SourceLifetime::Implicit => {
        let implicit = Lifetime::new("'s", Span::call_site());
        quote!(#implicit)
      }
      SourceLifetime::Fresh(_) => {
        let fresh = Lifetime::new(&self.fresh_lifetime_name, Span::call_site());
        quote!(#fresh)
      }
      SourceLifetime::Named(ref named) => quote!(#named),
    }
  }

  /// The generic arguments of the `Logos` implementation, or `None` without parameters.
  pub(super) fn generics(&self) -> Option<TokenStream> {
    if self.lifetime_params.is_empty() && self.types.is_empty() {
      return None;
    }

    let mut generics = self
      .lifetime_params
      .iter()
      .map(|param| {
        let lifetime = &param.lifetime;
        quote!(#lifetime)
      })
      .collect::<Vec<_>>();

    // Rename first lifetime to 's when source lifetime is implicit for backwards compatibility
    if self.source_lifetime.is_implicit()
      && let Some(first) = generics.first_mut()
    {
      *first = self.source_lifetime();
    }

    for assigned in self.types.iter().filter_map(|entry| entry.1.as_ref()) {
      let mut concrete = assigned.clone();
      self.normalize_source_lifetime(&mut concrete);
      generics.push(quote!(#concrete));
    }

    if generics.is_empty() {
      None
    } else {
      Some(quote!(<#(#generics),*>))
    }
  }

  /// The lifetime parameters of the `Logos` implementation.
  pub(super) fn lifetime_bounds(&self) -> TokenStream {
    let mut bounds = match self.source_lifetime {
      SourceLifetime::Implicit | SourceLifetime::Named(_) => Vec::new(),
      SourceLifetime::Fresh(_) => vec![self.source_lifetime()],
    };

    bounds.extend(self.lifetime_params.iter().map(|param| quote!(#param)));

    if self.source_lifetime.is_implicit() {
      let implicit = Lifetime::new("'s", Span::call_site());
      if let Some(first) = bounds.first_mut() {
        *first = quote!(#implicit);
      } else {
        bounds.push(quote!(#implicit));
      }
    }

    quote!(<#(#bounds),*>)
  }

  /// Replace each type parameter in `ty` with its concrete type.
  pub(super) fn substitute(&self, ty: &mut Type) {
    TypeSubstituter {
      params: self
    }
    .visit_type_mut(ty);
  }

  /// Replaces free lifetimes with `'s` when the source lifetime is implicit.
  pub(super) fn normalize_source_lifetime(&self, ty: &mut Type) {
    if self.source_lifetime.is_implicit() {
      ImplicitSourceLifetimeNormalizer::default().visit_type_mut(ty);
    }
  }
}

/// Replaces type parameters with their concrete types, leaving macros and verbatim types alone.
struct TypeSubstituter<'params> {
  /// The parameters and their concrete types.
  params: &'params TypeParams,
}

impl VisitMut for TypeSubstituter<'_> {
  fn visit_type_mut(&mut self, ty: &mut Type) {
    if matches!(*ty, Type::Macro(_) | Type::Verbatim(_)) {
      return;
    }
    if let Type::Path(ref type_path) = *ty
      && type_path.qself.is_none()
      && let Some(substitute) = self.params.find(&type_path.path)
    {
      *ty = substitute.clone();
      return;
    }

    visit_mut::visit_type_mut(self, ty);
  }
}

/// Replaces every lifetime not bound by a `for<...>` binder, and every elided reference lifetime,
/// with `'s`.
#[derive(Default)]
struct ImplicitSourceLifetimeNormalizer {
  /// The lifetimes bound by each enclosing binder, innermost last.
  bound_lifetimes: Vec<Vec<Ident>>,
}

impl ImplicitSourceLifetimeNormalizer {
  /// Enter a binder that binds `lifetimes`.
  fn push_bound_lifetimes(&mut self, lifetimes: &BoundLifetimes) {
    let names = lifetimes
      .lifetimes
      .iter()
      .filter_map(|param| match *param {
        GenericParam::Lifetime(ref lifetime_param) => Some(lifetime_param.lifetime.ident.clone()),
        GenericParam::Type(_) | GenericParam::Const(_) => None,
      })
      .collect();

    self.bound_lifetimes.push(names);
  }

  /// Whether an enclosing binder binds `lifetime`.
  fn is_bound(&self, lifetime: &Lifetime) -> bool {
    self.bound_lifetimes.iter().rev().any(|scope| scope.contains(&lifetime.ident))
  }
}

impl VisitMut for ImplicitSourceLifetimeNormalizer {
  fn visit_type_mut(&mut self, ty: &mut Type) {
    if matches!(*ty, Type::Macro(_) | Type::Verbatim(_)) {
      return;
    }

    visit_mut::visit_type_mut(self, ty);
  }

  fn visit_type_fn_ptr_mut(&mut self, function: &mut TypeFnPtr) {
    let depth = self.bound_lifetimes.len();
    if let Some(ref lifetimes) = function.lifetimes {
      self.push_bound_lifetimes(lifetimes);
    }
    visit_mut::visit_type_fn_ptr_mut(self, function);
    self.bound_lifetimes.truncate(depth);
  }

  fn visit_trait_bound_mut(&mut self, bound: &mut TraitBound) {
    let depth = self.bound_lifetimes.len();
    if let Some(ref lifetimes) = bound.lifetimes {
      self.push_bound_lifetimes(lifetimes);
    }
    visit_mut::visit_trait_bound_mut(self, bound);
    self.bound_lifetimes.truncate(depth);
  }

  fn visit_lifetime_mut(&mut self, lifetime: &mut Lifetime) {
    if !self.is_bound(lifetime) {
      *lifetime = Lifetime::new("'s", lifetime.span());
    }
  }

  fn visit_type_reference_mut(&mut self, reference: &mut TypeReference) {
    if reference.lifetime.is_none() {
      reference.lifetime = Some(Lifetime::new("'s", reference.and_token.span()));
    }

    visit_mut::visit_type_reference_mut(self, reference);
  }
}

#[cfg(test)]
mod tests {
  use proc_macro2::Span;
  use quote::ToTokens as _;
  use quote::quote;
  use strict_test_support::ComparisonFailure;
  use strict_test_support::ensure_eq;
  use syn::Type;
  use syn::parse_quote;

  use super::SourceLifetime;
  use super::TypeParams;
  use crate::derive::error::Errors;

  /// Result of comparing two values of the same type.
  type Compared<T> = Result<(), Box<ComparisonFailure<T, T>>>;

  /// The rendered diagnostics, generic arguments, lifetime parameters and source lifetime of a
  /// set of parameters.
  type Projection = (Option<String>, String, String, String);

  /// Validate `params` into `errors`, then render everything the generated implementation uses.
  fn projection(params: &TypeParams, mut errors: Errors) -> Projection {
    params.validate(&mut errors);
    (
      errors.render().map(|rendered| rendered.to_string()),
      params.generics().map_or_else(String::new, |generics| generics.to_string()),
      params.lifetime_bounds().to_string(),
      params.source_lifetime().to_string(),
    )
  }

  /// The tokens of `ty` as text.
  fn type_text(ty: &Type) -> String {
    ty.to_token_stream().to_string()
  }

  /// The expected projection without diagnostics.
  fn projected(generics: &str, bounds: &str, source: &str) -> Projection {
    (None, generics.to_owned(), bounds.to_owned(), source.to_owned())
  }

  #[test]
  fn zero_and_one_implicit_lifetimes_validate_and_project_to_source_lifetime() -> Compared<[Projection; 2]> {
    let zero = TypeParams::default();
    let mut one = TypeParams::default();
    one.add_lifetime(parse_quote!('input));

    ensure_eq(
      [projection(&zero, Errors::default()), projection(&one, Errors::default())],
      [projected("", "< 's >", "'s"), projected("< 's >", "< 's >", "'s")],
      "zero or one lifetime is valid and the source lifetime is the implicit 's",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn validation_reports_unassigned_types_before_each_implicit_lifetime_candidate() -> Compared<Vec<&'static str>> {
    let mut params = TypeParams::default();
    params.add_type(parse_quote!(T));
    params.add_lifetime(parse_quote!('first));
    params.add_lifetime(parse_quote!('second));

    let mut errors = Errors::default();
    params.validate(&mut errors);
    let rendered = errors.render().map_or_else(String::new, |tokens| tokens.to_string());

    let mut found = [
      ("unassigned", "Generic type parameter without a concrete type"),
      ("first", "Use #[logos(lifetime = 'first)]"),
      ("second", "Use #[logos(lifetime = 'second)]"),
    ]
    .into_iter()
    .filter_map(|(label, message)| rendered.find(message).map(|position| (position, label)))
    .collect::<Vec<_>>();
    found.sort_unstable();

    ensure_eq(
      found.into_iter().map(|(_, label)| label).collect(),
      vec!["unassigned", "first", "second"],
      "the unassigned type is reported first, then each lifetime in declaration order",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn fresh_and_named_source_modes_validate_and_preserve_projection_policies() -> Compared<[Projection; 2]> {
    let mut fresh = TypeParams::default();
    fresh.add_lifetime(parse_quote!('s));
    let mut fresh_errors = Errors::default();
    fresh.set_source_lifetime(quote!(none), &mut fresh_errors);

    let mut named = TypeParams::default();
    named.add_lifetime(parse_quote!('first));
    named.add_lifetime(parse_quote!('source));
    let mut named_errors = Errors::default();
    named.set_source_lifetime(quote!('source), &mut named_errors);

    ensure_eq(
      [projection(&fresh, fresh_errors), projection(&named, named_errors)],
      [
        projected("< 's >", "< 's_ , 's >", "'s_"),
        projected("< 'first , 'source >", "< 'first , 'source >", "'source"),
      ],
      "a fresh source lifetime avoids the declared names and a named one keeps every lifetime",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn transforms_every_structural_type_child() -> Compared<[String; 2]> {
    let params = TypeParams {
      types: vec![(parse_quote!(T), Some(parse_quote!(Concrete<'mapped>)))],
      ..TypeParams::default()
    };
    let mut ty: Type = parse_quote! {
      (
        [T; 2],
        (*const T, &'free T, &T),
        <T as Trait<&'free T>>::Assoc<T>,
        Wrapper<T, Item = T, Item: Trait<T>>,
        dyn for<'a> Fn(&'a T, &'free T) -> &'a T + 'free,
        impl for<'b> Trait<&'b T, Assoc = T> + Other<&'free T>,
        for<'c> fn(arg: &'c T, other: &'free T) -> (&'c T, T),
        type_macro!(T, &'free str),
      )
    };
    params.substitute(&mut ty);
    params.normalize_source_lifetime(&mut ty);

    let expected: Type = parse_quote! {
      (
        [Concrete<'s>; 2],
        (*const Concrete<'s>, &'s Concrete<'s>, &'s Concrete<'s>),
        <Concrete<'s> as Trait<&'s Concrete<'s>>>::Assoc<Concrete<'s>>,
        Wrapper<Concrete<'s>, Item = Concrete<'s>, Item: Trait<Concrete<'s>>>,
        dyn for<'a> Fn(&'a Concrete<'s>, &'s Concrete<'s>) -> &'a Concrete<'s> + 's,
        impl for<'b> Trait<&'b Concrete<'s>, Assoc = Concrete<'s>> + Other<&'s Concrete<'s>>,
        for<'c> fn(arg: &'c Concrete<'s>, other: &'s Concrete<'s>) -> (&'c Concrete<'s>, Concrete<'s>),
        type_macro!(T, &'free str),
      )
    };

    let expected_verbatim = Type::Verbatim(quote!(T, &'free str));
    let mut verbatim = expected_verbatim.clone();
    params.substitute(&mut verbatim);
    params.normalize_source_lifetime(&mut verbatim);

    ensure_eq(
      [type_text(&ty), type_text(&verbatim)],
      [type_text(&expected), type_text(&expected_verbatim)],
      "every nested type is substituted and normalized, except inside macros and verbatim types",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn substitution_treats_configured_type_as_atomic() -> Compared<String> {
    let params = TypeParams {
      types: vec![(parse_quote!(T), Some(parse_quote!(Wrapper<T>)))],
      ..TypeParams::default()
    };
    let mut ty: Type = parse_quote!(T);

    params.substitute(&mut ty);

    ensure_eq(
      type_text(&ty),
      type_text(&parse_quote!(Wrapper<T>)),
      "the substituted type is not substituted again",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn implicit_lifetime_rewrites_free_and_elided_references() -> Compared<String> {
    let params = TypeParams::default();
    let mut ty: Type = parse_quote!((&'static str, &'free str, &str));

    params.normalize_source_lifetime(&mut ty);

    ensure_eq(
      type_text(&ty),
      type_text(&parse_quote!((&'s str, &'s str, &'s str))),
      "named and elided reference lifetimes become 's",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn implicit_lifetime_preserves_higher_ranked_binders() -> Compared<String> {
    let params = TypeParams::default();
    let mut ty: Type = parse_quote!(for<'a> fn(&'a str, &'free str) -> &'a str);

    params.normalize_source_lifetime(&mut ty);

    ensure_eq(
      type_text(&ty),
      type_text(&parse_quote!(for<'a> fn(&'a str, &'s str) -> &'a str)),
      "lifetimes bound by a binder stay and free ones become 's",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn explicit_source_modes_preserve_type_lifetimes() -> Compared<Vec<String>> {
    let input: Type = parse_quote!((&'static str, &'free str, &str));
    let modes = [
      SourceLifetime::Fresh(Span::call_site()),
      SourceLifetime::Named(parse_quote!('source)),
    ];

    let normalized = modes
      .into_iter()
      .map(|source_lifetime| {
        let params = TypeParams {
          source_lifetime,
          ..TypeParams::default()
        };
        let mut actual = input.clone();
        params.normalize_source_lifetime(&mut actual);
        type_text(&actual)
      })
      .collect::<Vec<_>>();

    ensure_eq(
      normalized,
      vec![type_text(&input); 2],
      "an explicit source lifetime leaves every lifetime as written",
    )
    .map(drop)
    .map_err(Box::new)
  }
}
