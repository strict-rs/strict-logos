//! The `#[logos(subpattern name = ...)]` definitions and their substitution into patterns.

use std::collections::HashMap;
use std::sync::LazyLock;

use proc_macro2::Span;
use regex_automata::dfa::dense::BuildError;
use regex_automata::dfa::regex::Regex;
use syn::Ident;

use super::definition::Literal;
use crate::derive::error::Errors;
use crate::derive::pattern::Pattern;
use crate::derive::pattern::PatternKind;

/// This struct represents a logos subpattern, i.e.
/// `#[logos(subpattern my_subpattern = "regex")]`
/// These are regex subexpressions that can be referenced within
/// token regexes and other subpatterns to simplify complex expressions.
struct Subpattern {
  /// The name it is referenced by.
  name:    Ident,
  /// The pattern, wrapped in a group that sets its Unicode mode.
  pattern: String,
}

/// The subpatterns defined so far, by name.
pub(super) struct Subpatterns {
  /// The subpatterns, by name.
  map: HashMap<String, Subpattern>,
}

/// A regex used to read subpatterns, or why it could not be built.
type BuiltRegex = Result<Regex, Box<BuildError>>;

/// Matches a name that a subpattern reference can contain.
static SUBPATTERN_IDENT: LazyLock<BuiltRegex> = LazyLock::new(|| Regex::new("[0-9a-zA-Z_]+").map_err(Box::new));
/// Matches a subpattern reference, `(?&name)`.
static SUBPATTERN_GROUP: LazyLock<BuiltRegex> = LazyLock::new(|| Regex::new(r"\(\?\&[0-9a-zA-Z_]+\)").map_err(Box::new));

/// The regex in `compiled`, or `None` after reporting at `span` that it could not be built.
fn built<'regex>(compiled: &'regex BuiltRegex, span: Span, errors: &mut Errors) -> Option<&'regex Regex> {
  match *compiled {
    Ok(ref regex) => Some(regex),
    Err(ref error) => {
      errors.err(format!("Logos failed to build the regex it reads subpatterns with: {error}"), span);
      None
    }
  }
}

impl Subpatterns {
  /// Given a list of subpatterns, parse them sequentially and build a map of subpattern names to
  /// subpatterns.
  ///
  /// Returns any errors encountered through the `errors` argument. `utf8_mode` is passed to the
  /// regex compiler through a `(?u:<src>)` flag. Each subsequent subpattern is allowed to
  /// reference previous subpatterns.
  #[allow(
    clippy::single_call_fn,
    reason = "subpatterns are resolved once per derive, before any skip or variant pattern refers to them"
  )]
  pub(super) fn new(subpatterns: &[(Ident, Literal)], utf8_mode: bool, errors: &mut Errors) -> Self {
    let mut build = Self {
      map: HashMap::new()
    };
    for definition in subpatterns {
      let (ref name, ref pattern) = *definition;
      let name_string = name.to_string();

      let Some(ident_regex) = built(&SUBPATTERN_IDENT, name.span(), errors) else {
        continue;
      };
      if !ident_regex.is_match(&name_string) {
        errors.err(format!("Invalid subpattern name: `{name}`"), name.span());
        continue;
      }

      // The pattern is wrapped in a group that sets its Unicode mode.
      let flags = if pattern.unicode() { "u" } else { "-u" };
      let wrapped = format!("(?{flags}:{})", pattern.escape(false));
      let Some(subst_pattern) = build.subst_subpatterns(&wrapped, pattern.span(), errors) else {
        continue;
      };

      // Test compile the subpattern for better error messages
      // Compile w/ unicode mode, since the top level flag will set it on or off anyway
      let pat = match Pattern::compile(PatternKind::Regex, &subst_pattern, pattern.token().to_string(), true, false) {
        Ok(pat) => pat,
        Err(msg) => {
          errors.err(msg, pattern.span());
          continue;
        }
      };
      if utf8_mode && !pat.hir().properties().is_utf8() {
        errors.err(
          format!(
            concat!(
              "UTF-8 mode is requested, but the subpattern {} = {} can match invalid UTF-8.\n",
              "You can disable UTF-8 mode with #[logos(utf8 = false)]"
            ),
            name,
            pat.source()
          ),
          pattern.span(),
        );
        continue;
      }

      let subpattern = Subpattern {
        name:    name.clone(),
        pattern: subst_pattern,
      };
      if let Some(existing) = build.map.insert(name_string, subpattern) {
        errors.conflict(
          format!("Subpattern `{name}` already exists"),
          name.span(),
          "Previously assigned here",
          existing.name.span(),
        );
      }
    }

    build
  }

  /// Given a new regex string, substitute existing subpatterns into the string.
  /// i.e. turn `(?&my_subpattern)` into the actual regex for `my_subpattern`
  /// Returns none if any non-existent subpatterns are referenced.
  pub(super) fn subst_subpatterns(&self, pattern: &str, span: Span, errors: &mut Errors) -> Option<String> {
    let group_regex = built(&SUBPATTERN_GROUP, span, errors)?;
    let mut fragments = Vec::new();
    let mut was_error = false;

    let mut current_pos = 0;
    for group in group_regex.find_iter(pattern) {
      // Add the text before the match
      fragments.extend(pattern.get(current_pos..group.start()));

      // Extract the subpattern name between `(?&` and `)`
      let name = pattern
        .get(group.range())
        .and_then(|reference| reference.strip_prefix("(?&"))
        .and_then(|reference| reference.strip_suffix(')'))
        .unwrap_or_default();
      if let Some(subpattern) = self.map.get(name) {
        fragments.push(&subpattern.pattern);
      } else {
        was_error = true;
        errors.err(format!("Subpattern `{name}` not found"), span);
      }
      current_pos = group.end();
    }

    // Add the remaining text after the last match
    fragments.extend(pattern.get(current_pos..));

    if was_error { None } else { Some(fragments.concat()) }
  }
}
