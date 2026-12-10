//! Variant of JSON parser example, but
//! using borrowed string slices to avoid copies.
//!
//! Usage:
//! `cargo run --example json-borrowed <path/to/file>`
//!
//! Example:
//! `cargo run --example json-borrowed examples/example.json`

// ANCHOR: all
use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::io::Write as _;

use ariadne::ColorGenerator;
use ariadne::Label;
use ariadne::Report;
use ariadne::ReportKind;
use ariadne::Source;
use logos::Lexer;
use logos::Logos;
use logos::Span;

/// A parse failure with the span of input it concerns.
#[derive(Debug)]
struct ParseError {
  /// What went wrong.
  message: &'static str,
  /// Where it went wrong.
  span:    Span,
}

impl ParseError {
  /// A parse failure at `span`.
  const fn new(message: &'static str, span: Span) -> Self {
    Self {
      message,
      span,
    }
  }
}

// ANCHOR: tokens
/// All meaningful JSON tokens.
///
/// > NOTE: regexes for [`Token::Number`] and [`Token::String`] may not
/// > catch all possible values, especially for strings. If you find
/// > errors, please report them so that we can improve the regex.
#[derive(Debug, Logos)]
#[logos(skip r"[ \t\r\n\f]+")]
enum Token<'source> {
  /// `true` or `false`.
  #[token("false", |_| false)]
  #[token("true", |_| true)]
  Bool(bool),

  /// `{`.
  #[token("{")]
  BraceOpen,

  /// `}`.
  #[token("}")]
  BraceClose,

  /// `[`.
  #[token("[")]
  BracketOpen,

  /// `]`.
  #[token("]")]
  BracketClose,

  /// `:`.
  #[token(":")]
  Colon,

  /// `,`.
  #[token(",")]
  Comma,

  /// `null`.
  #[token("null")]
  Null,

  /// A number.
  #[regex(r"-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?", |lex| lex.slice().parse::<f64>().ok())]
  Number(f64),

  /// A quoted string, quotes included.
  #[regex(r#""([^"\\\x00-\x1F]|\\(["\\bnfrt/]|u[a-fA-F0-9]{4}))*""#, |lex| lex.slice())]
  String(&'source str),
}
// ANCHOR_END: tokens

// ANCHOR: values
/// Represent any valid JSON value.
#[derive(Debug)]
enum Value<'source> {
  /// null.
  Null,
  /// true or false.
  Bool(bool),
  /// Any floating point number.
  Number(f64),
  /// Any quoted string.
  String(&'source str),
  /// An array of values
  Array(Vec<Self>),
  /// An dictionary mapping keys and values.
  Object(BTreeMap<&'source str, Self>),
}
// ANCHOR_END: values

/// Write `items` separated by commas between `open` and `close`.
fn write_joined<I>(f: &mut fmt::Formatter<'_>, open: &str, items: I, close: &str) -> fmt::Result
where
  I: IntoIterator,
  I::Item: fmt::Display,
{
  f.write_str(open)?;
  for (index, entry) in items.into_iter().enumerate() {
    let separator = if index == 0 { "" } else { "," };
    write!(f, "{separator}{entry}")?;
  }
  f.write_str(close)
}

/// Prints the value as compact JSON.
impl fmt::Display for Value<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::Null => f.write_str("null"),
      Self::Bool(boolean) => write!(f, "{boolean}"),
      Self::Number(n) => write!(f, "{n}"),
      Self::String(text) => f.write_str(text),
      Self::Array(ref array) => write_joined(f, "[", array, "]"),
      Self::Object(ref map) => write_joined(f, "{", map.iter().map(|(key, element)| format!("{key}:{element}")), "}"),
    }
  }
}

// ANCHOR: value
/// Parse a token stream into a JSON value.
fn parse_value<'source>(lexer: &mut Lexer<'source, Token<'source>>) -> Result<Value<'source>, ParseError> {
  match lexer.next() {
    Some(Ok(Token::Bool(boolean))) => Ok(Value::Bool(boolean)),
    Some(Ok(Token::BraceOpen)) => parse_object(lexer),
    Some(Ok(Token::BracketOpen)) => parse_array(lexer),
    Some(Ok(Token::Null)) => Ok(Value::Null),
    Some(Ok(Token::Number(n))) => Ok(Value::Number(n)),
    Some(Ok(Token::String(text))) => Ok(Value::String(text)),
    Some(Ok(_) | Err(())) => Err(ParseError::new("unexpected token here (context: value)", lexer.span())),
    None => Err(ParseError::new("empty values are not allowed", lexer.span())),
  }
}
// ANCHOR_END: value

// ANCHOR: array
/// Parse a token stream into an array and return when
/// a valid terminator is found.
///
/// > NOTE: we assume '[' was consumed.
fn parse_array<'source>(lexer: &mut Lexer<'source, Token<'source>>) -> Result<Value<'source>, ParseError> {
  let mut array = Vec::new();
  let span = lexer.span();
  let mut awaits_comma = false;
  let mut awaits_value = false;

  while let Some(token) = lexer.next() {
    match token {
      Ok(Token::Bool(boolean)) if !awaits_comma => {
        array.push(Value::Bool(boolean));
        awaits_value = false;
      }
      Ok(Token::BraceOpen) if !awaits_comma => {
        let object = parse_object(lexer)?;
        array.push(object);
        awaits_value = false;
      }
      Ok(Token::BracketOpen) if !awaits_comma => {
        let sub_array = parse_array(lexer)?;
        array.push(sub_array);
        awaits_value = false;
      }
      Ok(Token::BracketClose) if !awaits_value => return Ok(Value::Array(array)),
      Ok(Token::Comma) if awaits_comma => awaits_value = true,
      Ok(Token::Null) if !awaits_comma => {
        array.push(Value::Null);
        awaits_value = false;
      }
      Ok(Token::Number(n)) if !awaits_comma => {
        array.push(Value::Number(n));
        awaits_value = false;
      }
      Ok(Token::String(text)) if !awaits_comma => {
        array.push(Value::String(text));
        awaits_value = false;
      }
      Ok(_) | Err(()) => return Err(ParseError::new("unexpected token here (context: array)", lexer.span())),
    }
    awaits_comma = !awaits_value;
  }
  Err(ParseError::new("unmatched opening bracket defined here", span))
}
// ANCHOR_END: array

// ANCHOR: object
/// Parse a token stream into an object and return when
/// a valid terminator is found.
///
/// > NOTE: we assume '{' was consumed.
fn parse_object<'source>(lexer: &mut Lexer<'source, Token<'source>>) -> Result<Value<'source>, ParseError> {
  let mut map = BTreeMap::new();
  let span = lexer.span();
  let mut awaits_comma = false;
  let mut awaits_key = false;

  while let Some(token) = lexer.next() {
    match token {
      Ok(Token::BraceClose) if !awaits_key => return Ok(Value::Object(map)),
      Ok(Token::Comma) if awaits_comma => awaits_key = true,
      Ok(Token::String(key)) if !awaits_comma => {
        if !matches!(lexer.next(), Some(Ok(Token::Colon))) {
          return Err(ParseError::new("unexpected token here, expecting ':'", lexer.span()));
        }
        let element = parse_value(lexer)?;
        drop(map.insert(key, element));
        awaits_key = false;
      }
      Ok(_) | Err(()) => return Err(ParseError::new("unexpected token here (context: object)", lexer.span())),
    }
    awaits_comma = !awaits_key;
  }
  Err(ParseError::new("unmatched opening brace defined here", span))
}
// ANCHOR_END: object

/// Why the example could not print the value.
#[derive(Debug, thiserror::Error)]
enum ExampleError {
  /// No file was named on the command line.
  #[error("expected a file argument")]
  MissingArgument,
  /// The file could not be read.
  #[error("failed to read {filename}")]
  Read {
    /// File that could not be read.
    filename: String,
    /// Reason the read failed.
    #[source]
    source:   io::Error,
  },
  /// The value or the error report could not be written.
  #[error("failed to write the output")]
  Write(#[from] io::Error),
  /// The file is not valid JSON; the report was printed to standard error.
  #[error("invalid JSON")]
  Invalid,
}

fn main() -> Result<(), ExampleError> {
  let filename = env::args().nth(1).ok_or(ExampleError::MissingArgument)?;
  let src = fs::read_to_string(&filename).map_err(|source| ExampleError::Read {
    filename: filename.clone(),
    source,
  })?;

  let mut lexer = Token::lexer(src.as_str());

  match parse_value(&mut lexer) {
    Ok(parsed) => writeln!(io::stdout().lock(), "{parsed}").map_err(ExampleError::Write),
    Err(ParseError {
      message,
      span,
    }) => {
      let mut colors = ColorGenerator::new();
      let color = colors.next();

      Report::build(ReportKind::Error, (&filename, span.clone()))
        .with_message("Invalid JSON")
        .with_label(Label::new((&filename, span)).with_message(message).with_color(color))
        .finish()
        .eprint((&filename, Source::from(src)))?;
      Err(ExampleError::Invalid)
    }
  }
}
// ANCHOR_END: all
