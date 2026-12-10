//! Lexer for variable definitions whose quoted values interpolate earlier variables.
//!
//! Usage:
//! `cargo run --example string-interpolation`

// ANCHOR: all
use std::collections::HashMap;

use logos::Lexer;
use logos::Logos;
use strict_test_support::ComparisonFailure;
use strict_test_support::ensure_eq;

// ANCHOR: lexers
/// Values of the variables defined so far, by name.
type SymbolTable = HashMap<String, String>;

/// Tokens of a variable definition.
#[derive(Logos, Debug, PartialEq, Eq, Clone)]
#[logos(skip r"\s+")]
#[logos(extras = SymbolTable)]
enum VariableDefinitionContext {
  /// A complete definition.
  #[regex(r"[[:alpha:]][[:alnum:]]*", variable_definition)]
  Id((String /* variable name */, String /* value */)),
  /// `=`.
  #[token("=")]
  Equals,
  /// `'`.
  #[token("'")]
  Quote,
}

/// Tokens inside a quoted string.
#[derive(Logos, Debug, PartialEq, Eq, Clone)]
#[logos(extras = SymbolTable)]
enum StringContext {
  /// The closing quote.
  #[token("'")]
  Quote,
  /// Literal text.
  #[regex("[^'$]+")]
  Content,
  /// An interpolation, already evaluated.
  #[token("${", evaluate_interpolation)]
  InterpolationStart(String /* evaluated value of the interpolation */),
  /// A `$` that does not start an interpolation.
  #[token("$")]
  DollarSign,
}

/// Tokens inside an interpolation.
#[derive(Logos, Debug, PartialEq, Eq, Clone)]
#[logos(skip r"\s+")]
#[logos(extras = SymbolTable)]
enum StringInterpolationContext {
  /// A variable, already looked up.
  #[regex(r"[[:alpha:]][[:alnum:]]*", get_variable_value)]
  Id(String /* value for the given id */),
  /// The opening quote of a nested string.
  #[token("'")]
  Quote,
  /// The end of the interpolation.
  #[token("}")]
  InterpolationEnd,
}
// ANCHOR_END: lexers

// ANCHOR: variable_definition
/// Read a quoted string up to its closing quote, evaluating interpolations, or `None` when the
/// string contains invalid input or never closes.
fn get_string_content(lex: &mut Lexer<'_, StringContext>) -> Option<String> {
  let mut content = String::new();
  while let Some(token) = lex.next() {
    match token.ok()? {
      StringContext::Content => content.push_str(lex.slice()),
      StringContext::DollarSign => content.push('$'),
      StringContext::InterpolationStart(evaluated) => content.push_str(&evaluated),
      StringContext::Quote => return Some(content),
    }
  }
  None
}

/// Read the rest of a definition and record the variable.
#[allow(
  clippy::single_call_fn,
  reason = "the `Id` definition token names this callback so the book can show it separately"
)]
fn variable_definition(lex: &mut Lexer<'_, VariableDefinitionContext>) -> Option<(String, String)> {
  let id = lex.slice().to_owned();
  let Some(Ok(VariableDefinitionContext::Equals)) = lex.next() else {
    return None;
  };
  let Some(Ok(VariableDefinitionContext::Quote)) = lex.next() else {
    return None;
  };

  let mut string_lexer = lex.clone().morph::<StringContext>();
  let text = get_string_content(&mut string_lexer)?;
  *lex = string_lexer.morph();
  drop(lex.extras_mut().insert(id.clone(), text.clone()));

  Some((id, text))
}
// ANCHOR_END: variable_definition

// ANCHOR: evaluate_interpolation
/// Evaluate an interpolation up to its closing brace, or `None` when it contains invalid input.
#[allow(
  clippy::single_call_fn,
  reason = "the `${` token names this callback so the book can show it separately"
)]
fn evaluate_interpolation(lex: &mut Lexer<'_, StringContext>) -> Option<String> {
  let mut interpolation_lexer = lex.clone().morph::<StringInterpolationContext>();
  let mut interpolation = String::new();
  while let Some(result) = interpolation_lexer.next() {
    match result.ok()? {
      StringInterpolationContext::Id(variable) => interpolation.push_str(&variable),
      StringInterpolationContext::Quote => {
        *lex = interpolation_lexer.morph();
        interpolation.push_str(&get_string_content(lex)?);
        interpolation_lexer = lex.clone().morph();
      }
      StringInterpolationContext::InterpolationEnd => break,
    }
  }
  *lex = interpolation_lexer.morph();
  Some(interpolation)
}
// ANCHOR_END: evaluate_interpolation

// ANCHOR: get_variable_value
/// Look up the value of a defined variable.
#[allow(
  clippy::single_call_fn,
  reason = "the interpolated `Id` token names this callback so the book can show it separately"
)]
fn get_variable_value(lex: &Lexer<'_, StringInterpolationContext>) -> Option<String> {
  lex.extras().get(lex.slice()).cloned()
}
// ANCHOR_END: get_variable_value

// ANCHOR: main
/// The definitions lexed from a source.
type Definitions = Vec<Result<VariableDefinitionContext, ()>>;

fn main() -> Result<(), ComparisonFailure<Definitions, Definitions>> {
  let lex = VariableDefinitionContext::lexer(
    "\
        name = 'Mark'\ngreeting = 'Hi ${name}!'\nsurname = 'Scott'\ngreeting2 = 'Hi ${name ' ' surname}!'\ngreeting3 = 'Hi ${name ' \
     ${surname}!'}!'\n",
  );
  let definition = |id: &str, text: &str| Ok(VariableDefinitionContext::Id((id.to_owned(), text.to_owned())));
  ensure_eq(
    lex.collect::<Definitions>(),
    vec![
      definition("name", "Mark"),
      definition("greeting", "Hi Mark!"),
      definition("surname", "Scott"),
      definition("greeting2", "Hi Mark Scott!"),
      definition("greeting3", "Hi Mark Scott!!"),
    ],
    "every definition resolves its interpolations, including nested strings",
  )
  .map(drop)
}
// ANCHOR_END: main

#[cfg(test)]
mod tests {
  use logos::Logos as _;
  use strict_test_support::ComparisonFailure;
  use strict_test_support::ensure_eq;

  use super::Definitions;
  use super::SymbolTable;
  use super::VariableDefinitionContext;

  /// Remaining tokens and symbol table after lexing an incomplete definition.
  type Rejected = (Definitions, SymbolTable);

  #[test]
  fn complete_definitions_cover_nested_interpolation() -> Result<(), ComparisonFailure<Definitions, Definitions>> {
    super::main()
  }

  /// Lex `source` to the end and return its tokens with the final symbol table.
  fn lex_all(source: &str) -> Rejected {
    let mut lexer = VariableDefinitionContext::lexer(source);
    let tokens = lexer.by_ref().collect();
    (tokens, lexer.into_extras())
  }

  #[test]
  fn missing_equals_rejects_the_definition_without_mutating_symbols() -> Result<(), ComparisonFailure<Rejected, Rejected>> {
    ensure_eq(lex_all("name"), (vec![Err(())], SymbolTable::new()), "a name alone is rejected").map(drop)
  }

  #[test]
  fn missing_opening_quote_rejects_the_definition_without_mutating_symbols() -> Result<(), ComparisonFailure<Rejected, Rejected>> {
    ensure_eq(
      lex_all("name ="),
      (vec![Err(())], SymbolTable::new()),
      "a definition without a quoted value is rejected",
    )
    .map(drop)
  }

  /// First token and final symbol table after lexing a source to the end.
  type FirstAndSymbols = (Option<Result<VariableDefinitionContext, ()>>, SymbolTable);

  #[test]
  fn invalid_interpolation_input_rejects_the_definition() -> Result<(), ComparisonFailure<FirstAndSymbols, FirstAndSymbols>> {
    let (tokens, symbols) = lex_all("name = 'Hi ${#}'");
    ensure_eq(
      (tokens.into_iter().next(), symbols),
      (Some(Err(())), SymbolTable::new()),
      "invalid input inside an interpolation rejects the definition and records no symbol",
    )
    .map(drop)
  }
}
// ANCHOR_END: all
