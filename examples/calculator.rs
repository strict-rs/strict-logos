//! Simple calculator.
//!
//! Usage:
//! `cargo run --example calculator <arithmetic expression>`
//!
//! Example:
//! `cargo run --example calculator '1 + 7 * (3 - 4) / 2'`
//!
//! Following constructs are supported:
//! - integer literals: `0`, `1`, `15`, etc.
//! - unary operator: `-`
//! - binary operators: `+`, `-`, `*`, `/`
//! - parentheses: `(`, `)`

// ANCHOR: all
use std::env;
use std::fmt;
use std::io;
use std::io::Write as _;
use std::ops::Range;

use chumsky::IterParser as _;
use chumsky::Parser;
use chumsky::error::Simple;
use chumsky::extra::Err;
use chumsky::primitive::just;
use chumsky::recursive::recursive;
use chumsky::select;
use logos::Logos;

// ANCHOR: tokens
/// Tokens of an arithmetic expression.
#[derive(Logos, Debug, PartialEq, Eq, Hash, Clone)]
#[logos(skip r"[ \t\n]+")]
#[logos(error = String)]
enum Token {
  /// Addition.
  #[token("+")]
  Plus,

  /// Subtraction or negation.
  #[token("-")]
  Minus,

  /// Multiplication.
  #[token("*")]
  Multiply,

  /// Division.
  #[token("/")]
  Divide,

  /// Opening parenthesis.
  #[token("(")]
  LParen,

  /// Closing parenthesis.
  #[token(")")]
  RParen,

  /// Integer literal.
  #[regex("[0-9]+", |lex| lex.slice().parse::<isize>().map_err(|error| error.to_string()))]
  Integer(isize),
}
// ANCHOR_END: tokens

// ANCHOR: ast
/// An arithmetic expression.
#[derive(Debug)]
enum Expr {
  /// Integer literal.
  Int(isize),

  /// Unary minus.
  Neg(Box<Self>),

  /// Addition.
  Add(Box<Self>, Box<Self>),
  /// Subtraction.
  Sub(Box<Self>, Box<Self>),
  /// Multiplication.
  Mul(Box<Self>, Box<Self>),
  /// Division.
  Div(Box<Self>, Box<Self>),
}
// ANCHOR_END: ast

/// Why an expression has no `isize` value.
#[derive(Debug, thiserror::Error)]
enum EvalError {
  /// An intermediate result does not fit in an `isize`.
  #[error("arithmetic overflow")]
  Overflow,
  /// A divisor evaluated to zero.
  #[error("division by zero")]
  DivisionByZero,
}

// ANCHOR: evaluator
impl Expr {
  /// Evaluate the expression.
  fn eval(&self) -> Result<isize, EvalError> {
    match *self {
      Self::Int(n) => Ok(n),
      Self::Neg(ref rhs) => rhs.eval()?.checked_neg().ok_or(EvalError::Overflow),
      Self::Add(ref lhs, ref rhs) => lhs.eval()?.checked_add(rhs.eval()?).ok_or(EvalError::Overflow),
      Self::Sub(ref lhs, ref rhs) => lhs.eval()?.checked_sub(rhs.eval()?).ok_or(EvalError::Overflow),
      Self::Mul(ref lhs, ref rhs) => lhs.eval()?.checked_mul(rhs.eval()?).ok_or(EvalError::Overflow),
      Self::Div(ref lhs, ref rhs) => match rhs.eval()? {
        0 => Err(EvalError::DivisionByZero),
        divisor => lhs.eval()?.checked_div(divisor).ok_or(EvalError::Overflow),
      },
    }
  }
}
// ANCHOR_END: evaluator

/// Prints the expression as an S-expression, such as `(+ 1 (* 2 3))`.
impl fmt::Display for Expr {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::Int(n) => write!(f, "{n}"),
      Self::Neg(ref rhs) => write!(f, "(- {rhs})"),
      Self::Add(ref lhs, ref rhs) => write!(f, "(+ {lhs} {rhs})"),
      Self::Sub(ref lhs, ref rhs) => write!(f, "(- {lhs} {rhs})"),
      Self::Mul(ref lhs, ref rhs) => write!(f, "(* {lhs} {rhs})"),
      Self::Div(ref lhs, ref rhs) => write!(f, "(/ {lhs} {rhs})"),
    }
  }
}

/// Constructor of a binary expression.
type Binary = fn(Box<Expr>, Box<Expr>) -> Expr;

// ANCHOR: parser
/// Parser from tokens to an expression.
#[allow(
  clippy::single_call_fn,
  reason = "the parser is the chumsky combinator chain that the book walks through on its own"
)]
fn parser<'src>() -> impl Parser<'src, &'src [Token], Expr, Err<Simple<'src, Token>>> {
  recursive(|expr| {
    let parenthesized = expr.delimited_by(just(Token::LParen), just(Token::RParen));
    let integer = select! {
        Token::Integer(n) => Expr::Int(n),
    };
    let atom = parenthesized.or(integer);

    let unary = just(Token::Minus).repeated().foldr(atom, |_op, rhs| Expr::Neg(Box::new(rhs)));

    let (mul, div, add, sub): (Binary, Binary, Binary, Binary) = (Expr::Mul, Expr::Div, Expr::Add, Expr::Sub);
    let product = unary.clone().foldl(
      just(Token::Multiply)
        .to(mul)
        .or(just(Token::Divide).to(div))
        .then(unary)
        .repeated(),
      |lhs, (make, rhs)| make(Box::new(lhs), Box::new(rhs)),
    );

    product.clone().foldl(
      just(Token::Plus)
        .to(add)
        .or(just(Token::Minus).to(sub))
        .then(product)
        .repeated(),
      |lhs, (make, rhs)| make(Box::new(lhs), Box::new(rhs)),
    )
  })
}
// ANCHOR_END: parser

/// Why the example could not print a result.
#[derive(Debug, thiserror::Error)]
enum CalculatorError {
  /// No expression was given on the command line.
  #[error("expected expression argument (e.g. `1 + 7 * (3 - 4) / 5`)")]
  MissingArgument,
  /// The expression contains input the lexer does not accept.
  #[error("lexer error at bytes {}..{}: {message}", span.start, span.end)]
  Lex {
    /// Byte range of the rejected input.
    span:    Range<usize>,
    /// Reason the input was rejected.
    message: String,
  },
  /// The tokens do not form an expression.
  #[error("parse error: {0}")]
  Parse(String),
  /// The expression has no value.
  #[error(transparent)]
  Eval(#[from] EvalError),
  /// The result could not be written to standard output.
  #[error("failed to write to standard output")]
  Write(#[from] io::Error),
}

// ANCHOR: main
fn main() -> Result<(), CalculatorError> {
  // reads the input expression from the command line
  let input = env::args().nth(1).ok_or(CalculatorError::MissingArgument)?;

  // creates a lexer instance from the input
  let lexer = Token::lexer(&input);

  // splits the input into tokens, using the lexer
  let mut tokens = vec![];
  for (token, span) in lexer.spanned() {
    tokens.push(token.map_err(|message| CalculatorError::Lex {
      span,
      message,
    })?);
  }

  // parses the tokens to construct an AST
  let ast = parser().parse(&tokens).into_result().map_err(|errors| {
    let messages: Vec<String> = errors.iter().map(ToString::to_string).collect();
    CalculatorError::Parse(messages.join("; "))
  })?;

  // evaluates the AST to get the result
  let result = ast.eval()?;
  let mut stdout = io::stdout().lock();
  writeln!(stdout, "[AST]\n{ast}\n\n[result]\n{result}")?;
  Ok(())
}
// ANCHOR_END: main
// ANCHOR_END: all
