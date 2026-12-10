//! Variant of the JSON parser example, using the [`Read`] trait to avoid storing the complete file
//! in memory.
//!
//! Usage:
//! `cargo run --example json-reader <path/to/file>`
//!
//! Example:
//! `cargo run --example json-reader examples/example.json`

use std::env;
use std::fmt;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Read;
use std::io::Write as _;
use std::str;

use ariadne::ColorGenerator;
use ariadne::Label;
use ariadne::Report;
use ariadne::ReportKind;
use ariadne::Source;
use logos::Lexer;
use logos::Logos;
use logos::Span;

/// Maximal number of bytes the lexer buffers while waiting for the end of a token.
const MAX_ALLOWED_BUFFER_LENGTH: usize = 4 * 1024 * 1024;
/// Minimal number of bytes to read from the file each time.
const READ_AT_LEAST_BYTES: usize = 4096;

/// All meaningful JSON tokens.
///
/// > NOTE: regexes for [`Token::Number`] and [`Token::String`] may not
/// > catch all possible values, especially for strings. If you find
/// > errors, please report them so that we can improve the regex.
#[derive(Debug, Logos)]
#[logos(skip r"[ \t\r\n\f]+", utf8 = false)]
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
  #[regex(r"-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?", |lex| str::from_utf8(lex.slice()).ok().and_then(|text| text.parse::<f64>().ok()))]
  Number(f64),

  /// A quoted string, quotes included.
  #[regex(r#""([^"\\\x00-\x1F]|\\(["\\bnfrt/]|u[a-fA-F0-9]{4}))*""#, |lex| str::from_utf8(lex.slice()).ok())]
  String(&'source str),
}

/// Prints the token as it appears in JSON.
impl fmt::Display for Token<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::Bool(boolean) => write!(f, "{boolean}"),
      Self::BraceOpen => f.write_str("{"),
      Self::BraceClose => f.write_str("}"),
      Self::BracketOpen => f.write_str("["),
      Self::BracketClose => f.write_str("]"),
      Self::Colon => f.write_str(":"),
      Self::Comma => f.write_str(","),
      Self::Null => f.write_str("null"),
      Self::Number(n) => write!(f, "{n}"),
      Self::String(text) => f.write_str(text),
    }
  }
}

/// Why the buffered lexer could not continue.
#[derive(Debug, thiserror::Error)]
enum ReaderError {
  /// The next token does not fit in the maximal buffer.
  #[error("the lexer needs a buffer of more than {MAX_ALLOWED_BUFFER_LENGTH} bytes to lex the next token")]
  TooLarge,
  /// The reader failed.
  #[error("failed to read the input")]
  Read(#[source] io::Error),
  /// A file offset does not fit in a `usize`.
  #[error("file offset overflow")]
  Overflow,
  /// The consumed length exceeds the buffered length.
  #[error("{consumed} consumed bytes exceed the {length} buffered bytes")]
  Offsets {
    /// Bytes consumed by earlier tokens.
    consumed: usize,
    /// Bytes in the buffer.
    length:   usize,
  },
}

/// Lexer over a buffer that is refilled from a reader.
#[derive(Default)]
struct BufferedLexer {
  /// Bytes read from the input that earlier tokens have not consumed, after the first `consumed`.
  buffer:            Vec<u8>,
  /// Bytes at the start of `buffer` that earlier tokens consumed.
  consumed:          usize,
  /// Input offset of the first byte of `buffer`.
  buffer_offset:     usize,
  /// Length of the last token.
  last_token_length: usize,
  /// Whether the reader has no more bytes.
  is_end:            bool,
}

impl BufferedLexer {
  /// Buffered bytes that no token has consumed yet.
  fn pending(&self) -> Result<&[u8], ReaderError> {
    self.buffer.get(self.consumed..).ok_or(ReaderError::Offsets {
      consumed: self.consumed,
      length:   self.buffer.len(),
    })
  }

  /// The next token, or `None` when more input is needed or the input ended.
  fn next(&mut self) -> Result<Option<Result<Token<'_>, ()>>, ReaderError> {
    let pending = self.buffer.get(self.consumed..).ok_or(ReaderError::Offsets {
      consumed: self.consumed,
      length:   self.buffer.len(),
    })?;
    let mut lexer = if self.is_end {
      Lexer::new(pending)
    } else {
      Lexer::new_partial(pending)
    };

    let Some(token) = lexer.next() else {
      return Ok(None);
    };
    let span = lexer.span();
    self.last_token_length = span.len();
    self.consumed = self.consumed.checked_add(span.end).ok_or(ReaderError::Overflow)?;
    Ok(Some(token))
  }

  /// Input span of the last token.
  fn span(&self) -> Result<Span, ReaderError> {
    let end = self.buffer_offset.checked_add(self.consumed).ok_or(ReaderError::Overflow)?;
    let start = end.checked_sub(self.last_token_length).ok_or(ReaderError::Overflow)?;
    Ok(start..end)
  }

  /// Drop the consumed bytes and read at least [`READ_AT_LEAST_BYTES`] more from `reader`.
  fn fill_from_read(&mut self, reader: &mut impl Read) -> Result<(), ReaderError> {
    let kept = self.pending()?.to_vec();
    self.buffer_offset = self.buffer_offset.checked_add(self.consumed).ok_or(ReaderError::Overflow)?;
    self.consumed = 0;
    self.buffer = kept;

    let filled = self.buffer.len();
    let capacity = filled.checked_add(READ_AT_LEAST_BYTES).ok_or(ReaderError::Overflow)?;
    if capacity > MAX_ALLOWED_BUFFER_LENGTH {
      return Err(ReaderError::TooLarge);
    }
    self.buffer.resize(capacity, 0);
    let spare = self.buffer.get_mut(filled..).ok_or(ReaderError::Offsets {
      consumed: filled,
      length:   capacity,
    })?;
    let read = reader.read(spare).map_err(ReaderError::Read)?;
    self.buffer.truncate(filled.checked_add(read).ok_or(ReaderError::Overflow)?);
    self.is_end = read == 0;
    Ok(())
  }
}

/// Why the example could not print the tokens.
#[derive(Debug, thiserror::Error)]
enum ExampleError {
  /// No file was named on the command line.
  #[error("expected a file argument")]
  MissingArgument,
  /// The file could not be opened or read again for the error report.
  #[error("failed to read {filename}")]
  Open {
    /// File that could not be read.
    filename: String,
    /// Reason the read failed.
    #[source]
    source:   io::Error,
  },
  /// The buffered lexer failed.
  #[error(transparent)]
  Reader(#[from] ReaderError),
  /// A token or an error report could not be written.
  #[error("failed to write the output")]
  Write(#[from] io::Error),
  /// The file contains invalid tokens; each was reported on standard error.
  #[error("invalid JSON")]
  Invalid,
}

fn main() -> Result<(), ExampleError> {
  let filename = env::args().nth(1).ok_or(ExampleError::MissingArgument)?;
  let open_error = |source| ExampleError::Open {
    filename: filename.clone(),
    source,
  };
  let mut file = File::open(&filename).map_err(open_error)?;
  let mut colors = ColorGenerator::new();
  let mut stdout = io::stdout().lock();
  let mut invalid = false;

  let mut lexer = BufferedLexer::default();
  loop {
    // We read as many tokens as possible
    while let Some(token) = lexer.next()? {
      if let Ok(lexed) = token {
        writeln!(stdout, "{lexed}")?;
      } else {
        invalid = true;
        let color = colors.next();
        let span = lexer.span()?;
        let src = fs::read_to_string(&filename).map_err(open_error)?;
        Report::build(ReportKind::Error, (&filename, span.clone()))
          .with_message("Invalid JSON")
          .with_label(Label::new((&filename, span)).with_message("Unexpected token").with_color(color))
          .finish()
          .eprint((&filename, Source::from(src)))?;
      }
    }
    if lexer.is_end {
      break; // We are done parsing
    }
    // We add extra data to the lexer buffer to keep running
    lexer.fill_from_read(&mut file)?;
  }

  if invalid { Err(ExampleError::Invalid) } else { Ok(()) }
}
