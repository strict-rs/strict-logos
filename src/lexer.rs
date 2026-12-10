//! The [`Lexer`] and the [`SpannedIter`] that pairs its tokens with their spans.

use core::fmt;
use core::fmt::Debug;
use core::mem;
use core::ops::Deref;
use core::ops::DerefMut;
use core::ops::Range;

use super::Logos;
use super::internal::LexerInternal;
use crate::source;
use crate::source::Source;

/// Byte range in the source.
pub type Span = Range<usize>;

/// Slice type of the source that `Token` is lexed from.
type SliceOf<'source, Token> = <<Token as Logos<'source>>::Source as Source>::Slice<'source>;

/// Reason [`Lexer::bump`] refused to extend the current token. The lexer is unchanged.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum BumpError {
  /// Adding the requested length to the end of the token overflows `usize`.
  #[error("extending the token that ends at byte {end} by {length} bytes overflows")]
  Overflow {
    /// End of the current token.
    end:    usize,
    /// Requested number of additional bytes.
    length: usize,
  },
  /// The requested end lies past the end of the source or inside a UTF-8 code point.
  #[error("byte {offset} is past the end of the source or not on a boundary")]
  Boundary {
    /// Requested end of the token.
    offset: usize,
  },
}

/// `Lexer` is the main struct of the crate that allows you to read through a
/// `Source` and produce tokens for enums implementing the `Logos` trait.
pub struct Lexer<'source, Token: Logos<'source>> {
  /// Input being lexed.
  source:      &'source Token::Source,
  /// Whether `source` is a prefix of the full input rather than all of it.
  is_prefix:   bool,
  /// Start of the current token.
  token_start: usize,
  /// End of the current token.
  token_end:   usize,
  /// Slice of the current token, checked when the token was committed.
  token:       SliceOf<'source, Token>,
  /// Source after the end of the current token, checked when the token was committed.
  rest:        SliceOf<'source, Token>,
  /// Extras associated with the `Token`.
  extras:      Token::Extras,
}

impl<'source, Token> Debug for Lexer<'source, Token>
where
  Token: Logos<'source>,
  Token::Source: Debug,
  Token::Extras: Debug,
{
  fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt
      .debug_struct("Lexer")
      .field("source", &self.source)
      .field("extras", &self.extras)
      .finish_non_exhaustive()
  }
}

impl<'source, Token: Logos<'source>> Lexer<'source, Token> {
  /// Create a new `Lexer`.
  ///
  /// Due to type inference, it might be more ergonomic to construct
  /// it by calling [`Token::lexer`](./trait.Logos.html#method.lexer) on any `Token` with derived
  /// `Logos`.
  #[must_use = "a lexer does nothing until it is iterated"]
  #[allow(
    clippy::single_call_fn,
    reason = "`Lexer::new` is the public constructor for full input with default extras; `Logos::lexer` is its only caller in this crate"
  )]
  pub fn new(source: &'source Token::Source) -> Self
  where
    Token::Extras: Default,
  {
    Self::with_extras(source, Default::default())
  }

  /// Create a new `Lexer` with the provided `Extras`.
  ///
  /// Due to type inference, it might be more ergonomic to construct
  /// it by calling [`Token::lexer_with_extras`](./trait.Logos.html#method.lexer_with_extras) on any
  /// `Token` with derived `Logos`.
  #[must_use = "a lexer does nothing until it is iterated"]
  pub fn with_extras(source: &'source Token::Source, extras: Token::Extras) -> Self {
    Self::start(source, false, extras)
  }

  /// Create a new `Lexer` with only a prefix of the full input `source`.
  ///
  /// The [`Lexer::next`] method will return `None` if more data is needed to know which token to
  /// emit.
  #[must_use = "a lexer does nothing until it is iterated"]
  pub fn new_partial(source: &'source Token::Source) -> Self
  where
    Token::Extras: Default,
  {
    Self::partial_with_extras(source, Default::default())
  }

  /// Create a new `Lexer` with the provided `Extras` and only a prefix of the full input `source`.
  ///
  /// The [`Lexer::next`] method will return `None` if more data is needed to know which token to
  /// emit.
  #[must_use = "a lexer does nothing until it is iterated"]
  #[allow(
    clippy::single_call_fn,
    reason = "`Lexer::partial_with_extras` is the public constructor for partial input with given extras; `Lexer::new_partial` is its \
              only caller in this crate"
  )]
  pub fn partial_with_extras(source: &'source Token::Source, extras: Token::Extras) -> Self {
    Self::start(source, true, extras)
  }

  /// A lexer at the start of `source` with no current token.
  fn start(source: &'source Token::Source, is_prefix: bool, extras: Token::Extras) -> Self {
    Lexer {
      source,
      is_prefix,
      token_start: 0,
      token_end: 0,
      token: SliceOf::<'source, Token>::default(),
      rest: source.as_slice(),
      extras,
    }
  }

  /// Source from which this Lexer is reading tokens.
  #[inline]
  #[must_use]
  pub const fn source(&self) -> &'source Token::Source {
    self.source
  }

  /// Extras associated with the `Token`.
  #[inline]
  #[must_use]
  pub const fn extras(&self) -> &Token::Extras {
    &self.extras
  }

  /// Mutable access to the extras associated with the `Token`, for example from a callback.
  #[inline]
  #[must_use]
  pub const fn extras_mut(&mut self) -> &mut Token::Extras {
    &mut self.extras
  }

  /// Consume the lexer and return its extras.
  #[inline]
  #[must_use]
  pub fn into_extras(self) -> Token::Extras {
    self.extras
  }

  /// Wrap the `Lexer` in an [`Iterator`] that pairs each token result with its [`Span`].
  ///
  /// # Example
  ///
  /// ```
  /// use logos::Logos;
  ///
  /// #[derive(Debug, PartialEq, Clone, Default)]
  /// enum LexingError {
  ///   NumberParseError,
  ///   #[default]
  ///   Other,
  /// }
  ///
  /// impl From<std::num::ParseIntError> for LexingError {
  ///   fn from(_: std::num::ParseIntError) -> Self {
  ///     LexingError::NumberParseError
  ///   }
  /// }
  ///
  /// impl From<std::num::ParseFloatError> for LexingError {
  ///   fn from(_: std::num::ParseFloatError) -> Self {
  ///     LexingError::NumberParseError
  ///   }
  /// }
  ///
  /// #[derive(Logos, Debug, PartialEq)]
  /// #[logos(error = LexingError)]
  /// enum Example {
  ///   #[regex(r"[ \n\t\f]+", logos::skip)]
  ///   Ignored,
  ///
  ///   #[regex("-?[0-9]+", |lex| lex.slice().parse())]
  ///   Integer(i64),
  ///
  ///   #[regex("-?[0-9]+\\.[0-9]+", |lex| lex.slice().parse())]
  ///   Float(f64),
  /// }
  ///
  /// let tokens: Vec<_> = Example::lexer("42 3.14 -5 f").spanned().collect();
  ///
  /// assert_eq!(tokens, &[
  ///   (Ok(Example::Integer(42)), 0..2),
  ///   (Ok(Example::Float(3.14)), 3..7),
  ///   (Ok(Example::Integer(-5)), 8..10),
  ///   (Err(LexingError::Other), 11..12), // 'f' is not a recognized token
  /// ],);
  /// ```
  #[inline]
  #[must_use = "a spanned iterator does nothing until it is iterated"]
  pub const fn spanned(self) -> SpannedIter<'source, Token> {
    SpannedIter {
      lexer: self
    }
  }

  /// Get the range for the current token in `Source`.
  #[inline]
  #[must_use]
  pub const fn span(&self) -> Span {
    self.token_start..self.token_end
  }

  /// Get a slice of the current token.
  #[inline]
  #[must_use]
  pub fn slice(&self) -> SliceOf<'source, Token> {
    self.token.clone()
  }

  /// Get a slice of the remaining source, starting at the end of the current token.
  #[inline]
  #[must_use]
  pub fn remainder(&self) -> SliceOf<'source, Token> {
    self.rest.clone()
  }

  /// Turn this lexer into a lexer for a new token type.
  ///
  /// The new lexer continues to point at the same span as the current lexer,
  /// and the current token becomes the error token of the new token type.
  #[must_use = "the morphed lexer replaces this one"]
  pub fn morph<Token2>(self) -> Lexer<'source, Token2>
  where
    Token2: Logos<'source, Source = Token::Source>,
    Token::Extras: Into<Token2::Extras>,
  {
    self.morph_map_extras(Into::into)
  }

  /// Turn this lexer into a lexer for a new token type, replacing the extras
  /// with the given value. The new lexer retains the current source, span,
  /// and partial-input mode.
  #[must_use = "the morphed lexer replaces this one"]
  pub fn morph_with_extras<Token2>(self, extras: Token2::Extras) -> Lexer<'source, Token2>
  where
    Token2: Logos<'source, Source = Token::Source>,
  {
    self.morph_map_extras(|_| extras)
  }

  /// Turn this lexer into a lexer for a new token type, mapping the current
  /// extras into the new ones with the provided closure. The new lexer retains
  /// the current source, span, and partial-input mode.
  #[must_use = "the morphed lexer replaces this one"]
  pub fn morph_map_extras<Token2, F>(self, f: F) -> Lexer<'source, Token2>
  where
    Token2: Logos<'source, Source = Token::Source>,
    F: FnOnce(Token::Extras) -> Token2::Extras,
  {
    Lexer {
      source:      self.source,
      is_prefix:   self.is_prefix,
      token_start: self.token_start,
      token_end:   self.token_end,
      token:       self.token,
      rest:        self.rest,
      extras:      f(self.extras),
    }
  }

  /// Turn this lexer into a lexer for a new token type, replacing the extras
  /// with their default value. The new lexer retains the current source, span,
  /// and partial-input mode.
  #[must_use = "the morphed lexer replaces this one"]
  pub fn morph_default_extras<Token2>(self) -> Lexer<'source, Token2>
  where
    Token2: Logos<'source, Source = Token::Source>,
    Token2::Extras: Default,
  {
    self.morph_with_extras(Token2::Extras::default())
  }

  /// Extend the current token by `length` bytes.
  ///
  /// # Errors
  ///
  /// Returns [`BumpError::Overflow`] when the new end overflows `usize`, and
  /// [`BumpError::Boundary`] when it lies past the end of the source or, for a `str` source, inside
  /// a UTF-8 code point. The lexer is unchanged in both cases.
  ///
  /// # Example
  ///
  /// ```rust
  /// use logos::BumpError;
  /// use logos::Lexer;
  /// use logos::Logos;
  ///
  /// #[derive(Logos, Debug, PartialEq)]
  /// enum Token {
  ///   #[token("<")]
  ///   Open,
  /// }
  ///
  /// let mut lex = Token::lexer("<é>");
  /// assert_eq!(lex.next(), Some(Ok(Token::Open)));
  /// assert_eq!(
  ///   lex.bump(1),
  ///   Err(BumpError::Boundary {
  ///     offset: 2
  ///   })
  /// );
  /// assert_eq!(lex.slice(), "<");
  /// assert_eq!(lex.bump(2), Ok(()));
  /// assert_eq!((lex.slice(), lex.remainder()), ("<é", ">"));
  /// ```
  pub fn bump(&mut self, length: usize) -> Result<(), BumpError> {
    let end = self.token_end.checked_add(length).ok_or(BumpError::Overflow {
      end: self.token_end,
      length,
    })?;
    let boundary = BumpError::Boundary {
      offset: end
    };
    let token = self.source.slice(self.token_start..end).ok_or(boundary)?;
    let rest = self.source.slice(end..self.source.len()).ok_or(boundary)?;
    self.token_end = end;
    self.token = token;
    self.rest = rest;
    Ok(())
  }

  /// Start the next token where the current one ends, with an empty slice.
  fn begin_token(&mut self) {
    self.token_start = self.token_end;
    self.token = SliceOf::<'source, Token>::default();
  }
}

impl<'source, Token> Clone for Lexer<'source, Token>
where
  Token: Logos<'source> + Clone,
  Token::Extras: Clone,
{
  fn clone(&self) -> Self {
    Lexer {
      source:      self.source,
      is_prefix:   self.is_prefix,
      token_start: self.token_start,
      token_end:   self.token_end,
      token:       self.token.clone(),
      rest:        self.rest.clone(),
      extras:      self.extras.clone(),
    }
  }
}

impl<'source, Token> Iterator for Lexer<'source, Token>
where
  Token: Logos<'source>,
{
  type Item = Result<Token, Token::Error>;

  #[inline]
  fn next(&mut self) -> Option<Result<Token, Token::Error>> {
    self.begin_token();

    Token::lex(self)
  }
}

/// Iterator that pairs tokens with their position in the source.
///
/// Look at [`Lexer::spanned`](./struct.Lexer.html#method.spanned) for documentation.
pub struct SpannedIter<'source, Token: Logos<'source>> {
  /// Lexer producing the tokens.
  lexer: Lexer<'source, Token>,
}

impl<'source, Token> Debug for SpannedIter<'source, Token>
where
  Token: Logos<'source>,
  Token::Source: Debug,
  Token::Extras: Debug,
{
  fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt.debug_struct("SpannedIter").field("lexer", &self.lexer).finish()
  }
}

// deriving Clone doesn't infer the necessary `Token::Extras: Clone` bound
impl<'source, Token> Clone for SpannedIter<'source, Token>
where
  Token: Logos<'source> + Clone,
  Token::Extras: Clone,
{
  fn clone(&self) -> Self {
    SpannedIter {
      lexer: self.lexer.clone()
    }
  }
}

impl<'source, Token> Iterator for SpannedIter<'source, Token>
where
  Token: Logos<'source>,
{
  type Item = (Result<Token, Token::Error>, Span);

  fn next(&mut self) -> Option<Self::Item> {
    self.lexer.next().map(|token| (token, self.lexer.span()))
  }
}

impl<'source, Token> Deref for SpannedIter<'source, Token>
where
  Token: Logos<'source>,
{
  type Target = Lexer<'source, Token>;

  fn deref(&self) -> &Lexer<'source, Token> {
    &self.lexer
  }
}

impl<'source, Token> DerefMut for SpannedIter<'source, Token>
where
  Token: Logos<'source>,
{
  fn deref_mut(&mut self) -> &mut Lexer<'source, Token> {
    &mut self.lexer
  }
}

/// Lexer operations that only the code generated by `#[derive(Logos)]` calls.
impl<'source, Token> LexerInternal<'source> for Lexer<'source, Token>
where
  Token: Logos<'source>,
{
  type Token = Token;

  #[inline]
  fn read<Chunk>(&self, offset: usize) -> Option<Chunk>
  where
    Chunk: source::Chunk<'source>,
  {
    self.source.read(offset)
  }

  #[inline]
  fn trivia(&mut self) {
    self.begin_token();
  }

  #[inline]
  fn end_to_boundary(&mut self, offset: usize) {
    self.token_end = self.source.find_boundary(offset);
  }

  #[inline]
  fn end(&mut self, offset: usize) {
    self.token_end = offset;
  }

  #[inline]
  fn commit(&mut self) -> bool {
    // `rest` starts at `token_start` until the token is committed, so one split yields both slices.
    let split = self
      .token_end
      .checked_sub(self.token_start)
      .and_then(|length| <Token::Source as Source>::split_slice(self.rest.clone(), length));
    if let Some((token, rest)) = split {
      self.token = token;
      self.rest = rest;
      true
    } else {
      self.token = mem::take(&mut self.rest);
      self.token_end = self.source.len();
      false
    }
  }

  #[inline]
  fn offset(&self) -> usize {
    self.token_start
  }

  #[inline]
  fn is_prefix(&self) -> bool {
    self.is_prefix
  }
}
