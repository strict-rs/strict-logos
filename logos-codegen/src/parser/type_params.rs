use proc_macro2::Ident;
use proc_macro2::Span;
use proc_macro2::TokenStream;
use quote::quote;
use syn::Lifetime;
use syn::LifetimeParam;
use syn::Path;
use syn::TraitBound;
use syn::Type;
use syn::TypeFnPtr;
use syn::TypeReference;
use syn::spanned::Spanned;
use syn::visit_mut;
use syn::visit_mut::VisitMut;

use crate::error::Errors;

#[derive(Default)]
pub enum SourceLifetime {
  /// Uses 's as the source and fixes all lifetimes to the source
  #[default]
  Implicit,
  /// Generate a fresh lifetime to use as the source
  Fresh(Span),
  /// Use the lifetime from the parameter list matching the provided lifetime
  Named(Lifetime),
}

impl SourceLifetime {
  fn is_implicit(&self) -> bool {
    matches!(self, Self::Implicit)
  }
}

pub struct TypeParams {
  lifetime_params:     Vec<LifetimeParam>,
  fresh_lifetime_name: String,
  source_lifetime:     SourceLifetime,
  type_params:         Vec<(Ident, Option<Type>)>,
}

impl Default for TypeParams {
  fn default() -> Self {
    Self {
      lifetime_params:     Default::default(),
      fresh_lifetime_name: String::from("'s"),
      source_lifetime:     Default::default(),
      type_params:         Default::default(),
    }
  }
}

impl TypeParams {
  pub fn add_lifetime(&mut self, lt: LifetimeParam) {
    self.lifetime_params.push(lt);
    while self
      .lifetime_params
      .iter()
      .any(|lt| lt.lifetime.ident == self.fresh_lifetime_name.trim_start_matches("\'"))
    {
      self.fresh_lifetime_name += "_";
    }
  }

  pub fn add_type(&mut self, param: Ident) {
    self.type_params.push((param, None));
  }

  pub fn set_type(&mut self, param: Ident, ty: TokenStream, errors: &mut Errors) {
    let ty = match syn::parse2::<Type>(ty) {
      Ok(ty) => ty,
      Err(err) => {
        errors.err(err.to_string(), err.span());
        return;
      }
    };

    match self.type_params.iter_mut().find(|(name, _)| *name == param) {
      Some((_, slot)) => {
        if let Some(previous) = slot.replace(ty) {
          errors
            .err(format!("{param} can only have one type assigned to it"), param.span())
            .err("Previously assigned here", previous.span());
        }
      }
      None => {
        errors.err(format!("{param} is not a declared type parameter"), param.span());
      }
    }
  }

  pub fn set_source_lifetime(&mut self, source_lifetime: TokenStream, errors: &mut Errors) {
    mod kw {
      syn::custom_keyword!(none);
    }

    if let Ok(none) = syn::parse2::<kw::none>(source_lifetime.clone()) {
      self.source_lifetime = SourceLifetime::Fresh(none.span());
    } else {
      match syn::parse2::<Lifetime>(source_lifetime) {
        Ok(lt) => {
          if self.lifetime_params.iter().all(|ltp| ltp.lifetime != lt) {
            let list = self
              .lifetime_params
              .iter()
              .map(|lt| format!("`{}`", lt.lifetime))
              .collect::<Vec<_>>()
              .join(", ");

            errors.err(
              format!("Lifetime `{lt}` not found in parameters\nAvailable lifetimes: {list}"),
              lt.span(),
            );
          }
          self.source_lifetime = SourceLifetime::Named(lt);
        }
        Err(err) => {
          errors.err(err.to_string(), err.span());
        }
      }
    }
  }

  pub fn source_lifetime_span(&self) -> Option<Span> {
    match &self.source_lifetime {
      SourceLifetime::Implicit => None,
      SourceLifetime::Fresh(span) => Some(*span),
      SourceLifetime::Named(lifetime) => Some(lifetime.span()),
    }
  }

  fn find(&self, path: &Path) -> Option<&Type> {
    for (ident, ty) in &self.type_params {
      if path.is_ident(ident) {
        return ty.as_ref();
      }
    }

    None
  }

  pub fn validate(&self, errors: &mut Errors) {
    for (param, assigned) in &self.type_params {
      if assigned.is_none() {
        errors.err(
          format!("Generic type parameter without a concrete type\n\nDefine a concrete type Logos can use: #[logos(type {param} = Type)]"),
          param.span(),
        );
      }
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

  pub fn source_lifetime(&self) -> TokenStream {
    match &self.source_lifetime {
      SourceLifetime::Implicit => {
        let lt = Lifetime::new("'s", Span::call_site());
        quote!(#lt)
      }
      SourceLifetime::Fresh(_) => {
        let lt = Lifetime::new(&self.fresh_lifetime_name, Span::call_site());
        quote!(#lt)
      }
      SourceLifetime::Named(lt) => quote!(#lt),
    }
  }

  pub fn generics(&self) -> Option<TokenStream> {
    if self.lifetime_params.is_empty() && self.type_params.is_empty() {
      return None;
    }

    let mut generics = self
      .lifetime_params
      .iter()
      .map(|lt| {
        let lt = &lt.lifetime;
        quote!(#lt)
      })
      .collect::<Vec<_>>();

    // Rename first lifetime to 's when source lifetime is implicit for backwards compatibility
    if self.source_lifetime.is_implicit()
      && let Some(lt) = generics.first_mut()
    {
      *lt = self.source_lifetime();
    }

    for (_param, replace) in self.type_params.iter() {
      if let Some(ty) = replace {
        let mut ty = ty.clone();
        self.normalize_source_lifetime(&mut ty);
        generics.push(quote!(#ty));
      }
    }

    if generics.is_empty() {
      None
    } else {
      Some(quote!(<#(#generics),*>))
    }
  }

  pub fn lifetime_bounds(&self) -> TokenStream {
    let mut bounds = match self.source_lifetime {
      SourceLifetime::Implicit | SourceLifetime::Named(_) => Vec::new(),
      SourceLifetime::Fresh(_) => vec![self.source_lifetime()],
    };

    bounds.extend(self.lifetime_params.iter().map(|lt| quote!(#lt)));

    if self.source_lifetime.is_implicit() {
      let lt = Lifetime::new("'s", Span::call_site());
      if bounds.is_empty() {
        bounds.push(quote!(#lt));
      } else {
        bounds[0] = quote!(#lt);
      }
    }

    quote!(<#(#bounds),*>)
  }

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

struct TypeSubstituter<'a> {
  params: &'a TypeParams,
}

impl VisitMut for TypeSubstituter<'_> {
  fn visit_type_mut(&mut self, ty: &mut Type) {
    match ty {
      Type::Path(type_path) if type_path.qself.is_none() => {
        if let Some(substitute) = self.params.find(&type_path.path) {
          *ty = substitute.clone();
          return;
        }
      }
      Type::Macro(_) | Type::Verbatim(_) => return,
      _ => {}
    }

    visit_mut::visit_type_mut(self, ty);
  }
}

#[derive(Default)]
struct ImplicitSourceLifetimeNormalizer {
  bound_lifetimes: Vec<Vec<Ident>>,
}

impl ImplicitSourceLifetimeNormalizer {
  fn push_bound_lifetimes(&mut self, lifetimes: &syn::BoundLifetimes) {
    let names = lifetimes
      .lifetimes
      .iter()
      .filter_map(|param| match param {
        syn::GenericParam::Lifetime(param) => Some(param.lifetime.ident.clone()),
        _ => None,
      })
      .collect();

    self.bound_lifetimes.push(names);
  }

  fn is_bound(&self, lifetime: &Lifetime) -> bool {
    self.bound_lifetimes.iter().rev().any(|scope| scope.contains(&lifetime.ident))
  }
}

impl VisitMut for ImplicitSourceLifetimeNormalizer {
  fn visit_type_mut(&mut self, ty: &mut Type) {
    if matches!(ty, Type::Macro(_) | Type::Verbatim(_)) {
      return;
    }

    visit_mut::visit_type_mut(self, ty);
  }

  fn visit_type_fn_ptr_mut(&mut self, function: &mut TypeFnPtr) {
    if let Some(lifetimes) = &function.lifetimes {
      self.push_bound_lifetimes(lifetimes);
      visit_mut::visit_type_fn_ptr_mut(self, function);
      self.bound_lifetimes.pop();
    } else {
      visit_mut::visit_type_fn_ptr_mut(self, function);
    }
  }

  fn visit_trait_bound_mut(&mut self, bound: &mut TraitBound) {
    if let Some(lifetimes) = &bound.lifetimes {
      self.push_bound_lifetimes(lifetimes);
      visit_mut::visit_trait_bound_mut(self, bound);
      self.bound_lifetimes.pop();
    } else {
      visit_mut::visit_trait_bound_mut(self, bound);
    }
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
  use quote::ToTokens;
  use syn::parse_quote;

  use super::*;

  fn assert_same_type(actual: &Type, expected: &Type) {
    assert_eq!(actual.to_token_stream().to_string(), expected.to_token_stream().to_string());
  }

  fn mapped_params() -> TypeParams {
    TypeParams {
      type_params: vec![(parse_quote!(T), Some(parse_quote!(Concrete<'mapped>)))],
      ..TypeParams::default()
    }
  }

  fn assert_valid(params: &TypeParams) {
    let mut errors = Errors::default();
    params.validate(&mut errors);
    assert!(errors.render().is_none());
  }

  fn tokens(tokens: Option<TokenStream>) -> String {
    tokens.map_or_else(String::new, |tokens| tokens.to_string())
  }

  #[test]
  fn zero_and_one_implicit_lifetimes_validate_and_project_to_source_lifetime() {
    let zero = TypeParams::default();
    assert_valid(&zero);
    assert_eq!(tokens(zero.generics()), "");
    assert_eq!(zero.lifetime_bounds().to_string(), "< 's >");
    assert_eq!(zero.source_lifetime().to_string(), "'s");

    let mut one = TypeParams::default();
    one.add_lifetime(parse_quote!('input));
    assert_valid(&one);
    assert_eq!(tokens(one.generics()), "< 's >");
    assert_eq!(one.lifetime_bounds().to_string(), "< 's >");
    assert_eq!(one.source_lifetime().to_string(), "'s");
  }

  #[test]
  fn validation_reports_unassigned_types_before_each_implicit_lifetime_candidate() {
    let mut params = TypeParams::default();
    params.add_type(parse_quote!(T));
    params.add_lifetime(parse_quote!('first));
    params.add_lifetime(parse_quote!('second));

    let mut errors = Errors::default();
    params.validate(&mut errors);
    let rendered = errors.render().expect("validation should report errors").to_string();

    let unassigned = rendered
      .find("Generic type parameter without a concrete type")
      .expect("missing unassigned type diagnostic");
    let first = rendered
      .find("Use #[logos(lifetime = 'first)]")
      .expect("missing first lifetime diagnostic");
    let second = rendered
      .find("Use #[logos(lifetime = 'second)]")
      .expect("missing second lifetime diagnostic");
    assert!(unassigned < first);
    assert!(first < second);
  }

  #[test]
  fn fresh_and_named_source_modes_validate_and_preserve_projection_policies() {
    let mut fresh = TypeParams::default();
    fresh.add_lifetime(parse_quote!('s));
    let mut fresh_errors = Errors::default();
    fresh.set_source_lifetime(quote!(none), &mut fresh_errors);
    assert!(fresh_errors.render().is_none());
    assert_valid(&fresh);
    assert_eq!(tokens(fresh.generics()), "< 's >");
    assert_eq!(fresh.lifetime_bounds().to_string(), "< 's_ , 's >");
    assert_eq!(fresh.source_lifetime().to_string(), "'s_");

    let mut named = TypeParams::default();
    named.add_lifetime(parse_quote!('first));
    named.add_lifetime(parse_quote!('source));
    let mut named_errors = Errors::default();
    named.set_source_lifetime(quote!('source), &mut named_errors);
    assert!(named_errors.render().is_none());
    assert_valid(&named);
    assert_eq!(tokens(named.generics()), "< 'first , 'source >");
    assert_eq!(named.lifetime_bounds().to_string(), "< 'first , 'source >");
    assert_eq!(named.source_lifetime().to_string(), "'source");
  }

  #[test]
  fn transforms_every_structural_type_child() {
    let params = mapped_params();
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

    assert_same_type(&ty, &expected);

    let expected_verbatim = Type::Verbatim(quote!(T, &'free str));
    let mut verbatim = expected_verbatim.clone();
    params.substitute(&mut verbatim);
    params.normalize_source_lifetime(&mut verbatim);
    assert_same_type(&verbatim, &expected_verbatim);
  }

  #[test]
  fn substitution_treats_configured_type_as_atomic() {
    let params = TypeParams {
      type_params: vec![(parse_quote!(T), Some(parse_quote!(Wrapper<T>)))],
      ..TypeParams::default()
    };
    let mut ty: Type = parse_quote!(T);

    params.substitute(&mut ty);

    assert_same_type(&ty, &parse_quote!(Wrapper<T>));
  }

  #[test]
  fn implicit_lifetime_rewrites_free_and_elided_references() {
    let params = TypeParams::default();
    let mut ty: Type = parse_quote!((&'static str, &'free str, &str));

    params.normalize_source_lifetime(&mut ty);

    assert_same_type(&ty, &parse_quote!((&'s str, &'s str, &'s str)));
  }

  #[test]
  fn implicit_lifetime_preserves_higher_ranked_binders() {
    let params = TypeParams::default();
    let mut ty: Type = parse_quote!(for<'a> fn(&'a str, &'free str) -> &'a str);

    params.normalize_source_lifetime(&mut ty);

    assert_same_type(&ty, &parse_quote!(for<'a> fn(&'a str, &'s str) -> &'a str));
  }

  #[test]
  fn explicit_source_modes_preserve_type_lifetimes() {
    let input: Type = parse_quote!((&'static str, &'free str, &str));
    let expected = input.clone();
    let modes = [
      SourceLifetime::Fresh(Span::call_site()),
      SourceLifetime::Named(parse_quote!('source)),
    ];

    for source_lifetime in modes {
      let params = TypeParams {
        source_lifetime,
        ..TypeParams::default()
      };
      let mut actual = input.clone();
      params.normalize_source_lifetime(&mut actual);
      assert_same_type(&actual, &expected);
    }
  }
}
