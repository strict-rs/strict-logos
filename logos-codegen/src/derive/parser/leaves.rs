//! Compiling skip, token and regex definitions into leaves.

use syn::Attribute;
use syn::Fields;
use syn::Variant;
use syn::spanned::Spanned as _;

use super::Parser;
use super::definition::Definition;
use super::definition::Literal;
use super::subpattern::Subpatterns;
use crate::derive::ERROR_ATTR;
use crate::derive::REGEX_ATTR;
use crate::derive::TOKEN_ATTR;
use crate::derive::leaf::Leaf;
use crate::derive::leaf::VariantKind;
use crate::derive::pattern::Pattern;
use crate::derive::pattern::PatternKind;

/// Compile the `#[logos(skip ...)]` patterns into skipped leaves.
#[allow(
  clippy::single_call_fn,
  reason = "skip patterns come from the enum attribute and compile before any variant"
)]
pub(super) fn skip_leaves(parser: &mut Parser, skips: Vec<Definition>, subpatterns: &Subpatterns) -> Vec<Leaf> {
  let mut pats = Vec::new();
  for skip in skips {
    let Some(pattern_source) = subpatterns.subst_subpatterns(&skip.literal.escape(false), skip.literal.span(), &mut parser.errors) else {
      continue;
    };

    let pattern = match Pattern::compile(
      PatternKind::Regex,
      &pattern_source,
      skip.literal.token().to_string(),
      skip.literal.unicode(),
      false,
    ) {
      Ok(pattern) => pattern,
      Err(err) => {
        parser.err(err, skip.literal.span());
        continue;
      }
    };
    greedy_dotall_check(&skip, &pattern, parser);

    let default_priority = pattern.priority();
    pats.push(
      Leaf::new(skip.literal.span(), pattern)
        .priority(skip.priority.unwrap_or(default_priority))
        .callback(skip.callback),
    );
  }
  pats
}

/// Shape of `variant`, reporting fields that Logos does not support.
#[allow(
  clippy::single_call_fn,
  reason = "a variant's field shape decides what its leaves emit, independent of its attributes"
)]
pub(super) fn variant_kind(parser: &mut Parser, variant: &mut Variant) -> VariantKind {
  let var_ident = variant.ident.clone();
  match variant.fields {
    Fields::Unit => VariantKind::Unit(var_ident),
    Fields::Unnamed(ref mut fields) => {
      let field_count = fields.unnamed.len();
      if field_count != 1 {
        parser.err(
          format!("Logos currently only supports variants with one field, found {field_count}"),
          fields.span(),
        );
      }

      match fields.unnamed.first_mut() {
        Some(field) => VariantKind::Value(var_ident, parser.get_type(&mut field.ty)),
        None => VariantKind::Skip,
      }
    }
    Fields::Named(ref fields) => {
      parser.err("Logos doesn't support named fields yet.", fields.span());

      VariantKind::Skip
    }
  }
}

/// Compile the `#[token]` and `#[regex]` attributes of a variant of shape `kind` into leaves.
#[allow(
  clippy::single_call_fn,
  reason = "the token and regex attributes of one variant are read in declaration order"
)]
pub(super) fn variant_leaves(
  parser: &mut Parser,
  subpatterns: &Subpatterns,
  kind: &VariantKind,
  attrs: &mut [Attribute],
  pats: &mut Vec<Leaf>,
) {
  for attr in attrs {
    let Some(attr_name) = attr.path().get_ident().map(ToString::to_string) else {
      continue;
    };

    match attr_name.as_str() {
      ERROR_ATTR => {
        parser.err(
          concat!(
            "Since 0.13 Logos no longer requires the #[error] variant.",
            "\n\n",
            "For help with migration see release notes: ",
            "https://github.com/maciejhirsz/logos/releases"
          ),
          attr.span(),
        );
      }
      TOKEN_ATTR => {
        let Some(definition) = parser.parse_definition_attr(attr) else {
          parser.err("Expected #[token(...)]", attr.span());
          continue;
        };
        if let Some(leaf) = token_leaf(parser, definition, kind) {
          pats.push(leaf);
        }
      }
      REGEX_ATTR => {
        let Some(definition) = parser.parse_definition_attr(attr) else {
          parser.err("Expected #[regex(...)]", attr.span());
          continue;
        };
        if let Some(leaf) = regex_leaf(parser, subpatterns, definition, kind) {
          pats.push(leaf);
        }
      }
      _ => (),
    }
  }
}

/// The leaf for a `#[token]` definition, or `None` after reporting why its pattern is invalid.
#[allow(
  clippy::single_call_fn,
  reason = "a token attribute matches its literal exactly unless `ignore(case)` asks for a regex"
)]
fn token_leaf(parser: &mut Parser, definition: Definition, kind: &VariantKind) -> Option<Leaf> {
  let bytes = match definition.literal {
    Literal::Utf8(ref lit_str) => lit_str.value().into_bytes(),
    Literal::Bytes(ref lit_byte_str) => lit_byte_str.value(),
  };
  let pattern = if definition.ignore_flags.ignore_case {
    let pattern_src = definition.literal.escape(true);
    let compiled = Pattern::compile(
      PatternKind::Token,
      &pattern_src,
      definition.literal.token().to_string(),
      definition.literal.unicode(),
      true,
    );
    match compiled {
      Ok(pattern) => pattern,
      Err(err) => {
        parser.err(err, definition.literal.span());
        return None;
      }
    }
  } else {
    Pattern::compile_lit(&bytes, definition.literal.token().to_string())
  };

  Some(
    Leaf::new(definition.literal.span(), pattern)
      .variant_kind(kind.clone())
      .priority(definition.priority.unwrap_or_else(|| bytes.len().saturating_mul(2)))
      .callback(definition.callback),
  )
}

/// The leaf for a `#[regex]` definition, or `None` after reporting why its pattern is invalid.
#[allow(
  clippy::single_call_fn,
  reason = "a regex attribute substitutes subpatterns before compiling its pattern"
)]
fn regex_leaf(parser: &mut Parser, subpatterns: &Subpatterns, definition: Definition, kind: &VariantKind) -> Option<Leaf> {
  let pattern_source = subpatterns.subst_subpatterns(&definition.literal.escape(false), definition.literal.span(), &mut parser.errors)?;

  let unicode = definition.literal.unicode();
  let ignore_case = definition.ignore_flags.ignore_case;
  let pattern = match Pattern::compile(
    PatternKind::Regex,
    &pattern_source,
    definition.literal.token().to_string(),
    unicode,
    ignore_case,
  ) {
    Ok(pattern) => pattern,
    Err(err) => {
      parser.err(err, definition.literal.span());
      return None;
    }
  };

  greedy_dotall_check(&definition, &pattern, parser);
  let default_priority = pattern.priority();
  Some(
    Leaf::new(definition.literal.span(), pattern)
      .variant_kind(kind.clone())
      .priority(definition.priority.unwrap_or(default_priority))
      .callback(definition.callback),
  )
}

/// Report every pattern that can match invalid UTF-8 while UTF-8 mode is requested.
#[allow(
  clippy::single_call_fn,
  reason = "the UTF-8 check runs once over all leaves, after every pattern has compiled"
)]
pub(super) fn check_utf8(parser: &mut Parser, pats: &[Leaf]) {
  for leaf in pats.iter().filter(|leaf| !leaf.pattern.hir().properties().is_utf8()) {
    parser.err(
      format!(
        concat!(
          "UTF-8 mode is requested, but the pattern {} of variant `{}` can match invalid UTF-8.\n",
          "You can disable UTF-8 mode with #[logos(utf8 = false)]"
        ),
        leaf.pattern.source(),
        leaf.kind
      ),
      leaf.span,
    );
  }
}

/// Report a greedy unbounded dot repetition unless the definition allows it.
fn greedy_dotall_check(definition: &Definition, pattern: &Pattern, parser: &mut Parser) {
  let allow_greedy = definition.allow_greedy.unwrap_or(false);
  if !allow_greedy && pattern.check_for_greedy_all() {
    parser.err(
      concat!(
        "This pattern contains an unbounded greedy dot repetition, i.e. `.*` or `.+` ",
        "(or a character class that is equivalent to a dot, i.e., `[^\\n]*`). ",
        "This will cause the entirety of the input to be read for every token. ",
        "Consider making your repetition non-greedy or changing it to a more ",
        "specific character class. If this is the intended behavior, add ",
        "#[regex(..., allow_greedy = true)] or",
        "#[logos(skip(..., allow_greedy = true))]"
      ),
      definition.literal.span(),
    );
  }
}
