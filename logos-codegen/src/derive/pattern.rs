//! Patterns compiled from `#[token]` and `#[regex]` attributes.

use core::fmt;
use core::str;
use std::sync::LazyLock;

use regex_syntax::ParserBuilder;
use regex_syntax::hir::Dot;
use regex_syntax::hir::Hir;
use regex_syntax::hir::HirKind;

/// Every form of `.`, used to recognize unbounded greedy dot repetitions.
static DOT_HIRS: LazyLock<[Hir; 6]> = LazyLock::new(|| {
  [
    Hir::dot(Dot::AnyChar),
    Hir::dot(Dot::AnyByte),
    Hir::dot(Dot::AnyByteExceptLF),
    Hir::dot(Dot::AnyCharExceptLF),
    Hir::dot(Dot::AnyByteExceptCRLF),
    Hir::dot(Dot::AnyCharExceptCRLF),
  ]
});

/// Attribute a pattern was written in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PatternKind {
  /// `#[token(...)]`.
  Token,
  /// `#[regex(...)]`.
  Regex,
}

/// A parsed pattern with the source it was written as.
#[derive(Clone, Debug)]
pub(super) struct Pattern {
  /// Attribute the pattern was written in, used by the display impl.
  kind:   PatternKind,
  /// The original source literal for this pattern
  source: String,
  /// The parsed regex HIR for this pattern
  hir:    Hir,
}

impl Pattern {
  /// Create a new pattern from a regex string source.
  ///
  /// # Arguments
  ///
  /// - `unicode`: whether the regex pattern should match bytes (false), or UTF-8 codepoints (true)
  /// - `ignore_case`: whether to set the `(?i)` flag for the entire pattern.
  pub(super) fn compile(kind: PatternKind, regex: &str, source: String, unicode: bool, ignore_case: bool) -> Result<Self, String> {
    // UTF-8 mode is disabled here so we can give prettier error messages
    // later in the compilation process. See logos_codegen/src/lib.rs for
    // the UTF-8 checking.
    let hir = ParserBuilder::new()
      .utf8(false)
      .unicode(unicode)
      .case_insensitive(ignore_case)
      .build()
      .parse(regex)
      .map_err(|err| format!("{err}"))?;

    Ok(Self {
      kind,
      source,
      hir,
    })
  }

  /// Create a pattern that matches a literal.
  ///
  /// This function avoids escaping by constructing an `Hir::literal` directly. `source` is the
  /// literal as written.
  #[allow(
    clippy::single_call_fn,
    reason = "token literals without `ignore(case)` skip regex parsing and build their HIR directly"
  )]
  pub(super) fn compile_lit(bytes: &[u8], source: String) -> Self {
    Self {
      kind: PatternKind::Token,
      source,
      hir: Hir::literal(bytes),
    }
  }

  /// Get the default priority for a pattern
  pub(super) fn priority(&self) -> usize {
    Self::complexity(&self.hir)
  }

  /// Count two priority units per character, non-UTF-8 literal byte, or class and apply repetition
  /// minimums.
  fn complexity(hir: &Hir) -> usize {
    match *hir.kind() {
      HirKind::Empty | HirKind::Look(_) => 0,
      HirKind::Literal(ref lit) => str::from_utf8(&lit.0)
        .map_or(lit.0.len(), |text| text.chars().count())
        .saturating_mul(2),
      HirKind::Class(_) => 2,
      HirKind::Repetition(ref repetition) => {
        usize::try_from(repetition.min).map_or(usize::MAX, |min| min.saturating_mul(Self::complexity(&repetition.sub)))
      }
      HirKind::Capture(ref capture) => Self::complexity(&capture.sub),
      HirKind::Concat(ref hirs) => hirs.iter().map(Self::complexity).fold(0, usize::saturating_add),
      HirKind::Alternation(ref hirs) => hirs.iter().map(Self::complexity).min().unwrap_or(0),
    }
  }

  /// Return true if this pattern contains a non-greedy `.+` or `.*`
  pub(super) fn check_for_greedy_all(&self) -> bool {
    Self::has_greedy_all(&self.hir)
  }

  /// Whether `hir` contains an unbounded greedy repetition of a dot.
  fn has_greedy_all(hir: &Hir) -> bool {
    match *hir.kind() {
      HirKind::Repetition(ref repetition) => {
        let is_dot = DOT_HIRS.contains(&repetition.sub);
        let is_unbounded = repetition.max.is_none();
        let is_greedy = repetition.greedy;

        is_dot && is_unbounded && is_greedy
      }
      HirKind::Empty | HirKind::Literal(_) | HirKind::Class(_) | HirKind::Look(_) => false,
      HirKind::Capture(ref capture) => Self::has_greedy_all(&capture.sub),
      HirKind::Concat(ref hirs) | HirKind::Alternation(ref hirs) => hirs.iter().any(Self::has_greedy_all),
    }
  }

  /// Get a reference to a pattern's Hir
  pub(super) const fn hir(&self) -> &Hir {
    &self.hir
  }

  /// Get a reference to the original source string of the pattern
  pub(super) fn source(&self) -> &str {
    &self.source
  }
}

impl fmt::Display for Pattern {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self.kind {
      PatternKind::Token => write!(f, "#[token({})]", self.source),
      PatternKind::Regex => write!(f, "#[regex({})]", self.source),
    }
  }
}

#[cfg(test)]
mod tests {
  use strict_test_support::ComparisonFailure;
  use strict_test_support::ensure_eq;

  use super::Pattern;

  /// Priorities of the Unicode and binary literals in that order.
  type Priorities = [usize; 2];

  #[test]
  fn priority_counts_unicode_scalars_and_preserves_non_utf8_bytes() -> Result<(), ComparisonFailure<Priorities, Priorities>> {
    let text = Pattern::compile_lit("\u{e9}".as_bytes(), String::from(r#""\u{e9}""#));
    let binary = Pattern::compile_lit(b"\xc3\xff", String::from(r#"b"\xc3\xff""#));
    ensure_eq(
      [text.priority(), binary.priority()],
      [2, 4],
      "two bytes can represent one Unicode scalar or two byte positions",
    )
    .map(drop)
  }
}
