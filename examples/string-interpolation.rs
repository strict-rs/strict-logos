// ANCHOR: all
use std::collections::HashMap;

use logos::Lexer;
use logos::Logos;

// ANCHOR: lexers
type SymbolTable = HashMap<String, String>;

#[derive(Logos, Debug, PartialEq, Clone)]
#[logos(skip r"\s+")]
#[logos(extras = SymbolTable)]
enum VariableDefinitionContext {
  #[regex(r"[[:alpha:]][[:alnum:]]*", variable_definition)]
  Id((String /* variable name */, String /* value */)),
  #[token("=")]
  Equals,
  #[token("'")]
  Quote,
}

#[derive(Logos, Debug, PartialEq, Clone)]
#[logos(extras = SymbolTable)]
enum StringContext {
  #[token("'")]
  Quote,
  #[regex("[^'$]+")]
  Content,
  #[token("${", evaluate_interpolation)]
  InterpolationStart(String /* evaluated value of the interpolation */),
  #[token("$")]
  DollarSign,
}

#[derive(Logos, Debug, PartialEq, Clone)]
#[logos(skip r"\s+")]
#[logos(extras = SymbolTable)]
enum StringInterpolationContext {
  #[regex(r"[[:alpha:]][[:alnum:]]*", get_variable_value)]
  Id(String /* value for the given id */),
  #[token("'")]
  Quote,
  #[token("}")]
  InterpolationEnd,
}
// ANCHOR_END: lexers

// ANCHOR: variable_definition
fn get_string_content(lex: &mut Lexer<StringContext>) -> String {
  let mut s = String::new();
  while let Some(Ok(token)) = lex.next() {
    match token {
      StringContext::Content => s.push_str(lex.slice()),
      StringContext::DollarSign => s.push('$'),
      StringContext::InterpolationStart(value) => s.push_str(&value),
      StringContext::Quote => break,
    }
  }
  s
}

fn variable_definition(lex: &mut Lexer<VariableDefinitionContext>) -> Option<(String, String)> {
  let id = lex.slice().to_string();
  let Some(Ok(VariableDefinitionContext::Equals)) = lex.next() else {
    return None;
  };
  let Some(Ok(VariableDefinitionContext::Quote)) = lex.next() else {
    return None;
  };

  let mut string_lexer = lex.clone().morph::<StringContext>();
  let value = get_string_content(&mut string_lexer);
  *lex = string_lexer.morph();
  lex.extras.insert(id.clone(), value.clone());

  Some((id, value))
}
// ANCHOR_END: variable_definition

// ANCHOR: evaluate_interpolation
fn evaluate_interpolation(lex: &mut Lexer<StringContext>) -> Option<String> {
  let mut lex2 = lex.clone().morph::<StringInterpolationContext>();
  let mut interpolation = String::new();
  while let Some(result) = lex2.next() {
    match result {
      Ok(token) => match token {
        StringInterpolationContext::Id(value) => interpolation.push_str(&value),
        StringInterpolationContext::Quote => {
          *lex = lex2.morph();
          interpolation.push_str(&get_string_content(lex));
          lex2 = lex.clone().morph();
        }
        StringInterpolationContext::InterpolationEnd => break,
      },
      Err(()) => panic!("Interpolation error"),
    }
  }
  *lex = lex2.morph();
  Some(interpolation)
}
// ANCHOR_END: evaluate_interpolation

// ANCHOR: get_variable_value
fn get_variable_value(lex: &mut Lexer<StringInterpolationContext>) -> Option<String> {
  if let Some(value) = lex.extras.get(lex.slice()) {
    return Some(value.clone());
  }
  None
}
// ANCHOR_END: get_variable_value

// ANCHOR: main
fn test_variable_definition(expected_id: &str, expected_value: &str, token: Option<Result<VariableDefinitionContext, ()>>) {
  if let Some(Ok(VariableDefinitionContext::Id((id, value)))) = token {
    assert_eq!(id, expected_id);
    assert_eq!(value, expected_value);
  } else {
    panic!("Expected key: {} not found", expected_id);
  }
}

fn main() {
  let mut lex = VariableDefinitionContext::lexer(
    "\
        name = 'Mark'\ngreeting = 'Hi ${name}!'\nsurname = 'Scott'\ngreeting2 = 'Hi ${name ' ' surname}!'\ngreeting3 = 'Hi ${name ' \
     ${surname}!'}!'\n",
  );
  test_variable_definition("name", "Mark", lex.next());
  test_variable_definition("greeting", "Hi Mark!", lex.next());
  test_variable_definition("surname", "Scott", lex.next());
  test_variable_definition("greeting2", "Hi Mark Scott!", lex.next());
  test_variable_definition("greeting3", "Hi Mark Scott!!", lex.next());
}
// ANCHOR_END: main

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn complete_definitions_cover_nested_interpolation() {
    super::main();
  }

  #[test]
  fn missing_equals_rejects_the_definition_without_mutating_symbols() {
    let mut lexer = VariableDefinitionContext::lexer("name");

    assert_eq!(lexer.next(), Some(Err(())));
    assert_eq!(lexer.next(), None);
    assert!(lexer.extras.is_empty());
  }

  #[test]
  fn missing_opening_quote_rejects_the_definition_without_mutating_symbols() {
    let mut lexer = VariableDefinitionContext::lexer("name =");

    assert_eq!(lexer.next(), Some(Err(())));
    assert_eq!(lexer.next(), None);
    assert!(lexer.extras.is_empty());
  }
}
// ANCHOR_END: all
