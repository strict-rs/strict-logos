//! Leaves of the lexer graph: the patterns, their variants and their callbacks.

use core::fmt;
use core::fmt::Display;

use proc_macro2::Span;
use proc_macro2::TokenStream;
use regex_automata::PatternID;
use syn::Ident;
use syn::spanned::Spanned as _;

use crate::derive::pattern::Pattern;

/// Shape of the enum variant a leaf produces.
#[derive(Clone, Debug)]
pub(super) enum VariantKind {
  /// A variant without fields.
  Unit(Ident),
  /// A variant with one field of the given type.
  Value(Ident, TokenStream),
  /// No variant: the match is skipped.
  Skip,
}

impl Display for VariantKind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::Unit(ref ident) => write!(f, "::{ident}"),
      Self::Value(ref ident, _) => write!(f, "::{ident}(_)"),
      Self::Skip => f.write_str("::<skip>"),
    }
  }
}

/// Callback run when a leaf matches.
#[derive(Clone, Debug)]
pub(super) enum Callback {
  /// A path to a function.
  Label(TokenStream),
  /// A closure written in the attribute.
  Inline(InlineCallback),
}

impl Callback {
  /// Span of the callback in the attribute.
  pub(super) fn span(&self) -> Span {
    match *self {
      Self::Label(ref tokens) => tokens.span(),
      Self::Inline(ref inline) => inline.span,
    }
  }
}

/// A closure written in a `#[token]`, `#[regex]` or `#[logos]` attribute.
#[derive(Clone, Debug)]
pub(super) struct InlineCallback {
  /// Name of the lexer parameter.
  pub(super) arg:  Ident,
  /// Body of the closure.
  pub(super) body: TokenStream,
  /// Span of the closure.
  pub(super) span: Span,
}

impl From<InlineCallback> for Callback {
  fn from(inline: InlineCallback) -> Self {
    Self::Inline(inline)
  }
}

/// A pattern with the variant it produces, its priority and its callback.
#[derive(Debug, Clone)]
pub(super) struct Leaf {
  /// Pattern that the leaf matches.
  pub(super) pattern:  Pattern,
  /// Span of the attribute that defined the leaf.
  pub(super) span:     Span,
  /// Priority used to choose between leaves that match the same input.
  pub(super) priority: usize,
  /// Variant the leaf produces.
  pub(super) kind:     VariantKind,
  /// Callback run on a match.
  pub(super) callback: Option<Callback>,
}

impl Leaf {
  /// A skipped leaf for `pattern` with priority zero and no callback.
  pub(super) const fn new(span: Span, pattern: Pattern) -> Self {
    Self {
      pattern,
      span,
      priority: 0,
      kind: VariantKind::Skip,
      callback: None,
    }
  }

  /// The leaf producing `kind`.
  #[must_use]
  pub(super) fn variant_kind(self, kind: VariantKind) -> Self {
    Self {
      kind,
      ..self
    }
  }

  /// The leaf running `callback`.
  #[must_use]
  pub(super) fn callback(self, callback: Option<Callback>) -> Self {
    Self {
      callback,
      ..self
    }
  }

  /// The leaf with `priority`.
  #[must_use]
  pub(super) fn priority(self, priority: usize) -> Self {
    Self {
      priority,
      ..self
    }
  }
}

impl Display for Leaf {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{} {}", self.pattern, self.kind)
  }
}

/// Index of a leaf, equal to the regex pattern ID that matches it.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(super) struct LeafId(pub(super) usize);

impl From<PatternID> for LeafId {
  fn from(pattern: PatternID) -> Self {
    Self(pattern.as_usize())
  }
}
