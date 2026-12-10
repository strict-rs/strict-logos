//! Inputs a [`Lexer`](crate::Lexer) reads.
//!
//! * [`Source`] is implemented for `str`, `[u8]` and every type that dereferences to one of them.
//! * [`Chunk`] is a fixed number of bytes read from a [`Source`] in one step.

use core::fmt::Debug;
use core::ops::Deref;
use core::ops::Range;

/// A slice split in two by [`Source::split_slice`].
type SplitSlice<'a, S> = (<S as Source>::Slice<'a>, <S as Source>::Slice<'a>);

/// Input that a [`Lexer`](crate::Lexer) can read.
///
/// It is implemented for `str`, `[u8]` and every type that dereferences to a `Source`. Implement it
/// yourself only for a new kind of input.
pub trait Source {
  /// Borrowed part of this source, such as `&str` for a `str` source. `Default` is the empty slice.
  type Slice<'a>: PartialEq + Eq + Debug + Clone + Default
  where
    Self: 'a;

  /// Length of the source in bytes.
  fn len(&self) -> usize;

  /// Whether the source has no bytes.
  fn is_empty(&self) -> bool {
    self.len() == 0
  }

  /// Read [`Chunk::SIZE`] bytes starting at `offset`, or `None` when they do not all lie within the
  /// source.
  ///
  /// Matching fixed-size byte arrays this way is fast, because the compiler knows their lengths.
  ///
  /// ```rust
  /// use logos::Source;
  ///
  /// let foo = "foo";
  ///
  /// assert_eq!(foo.read(0), Some(b"foo")); // Option<&[u8; 3]>
  /// assert_eq!(foo.read(0), Some(b"fo")); // Option<&[u8; 2]>
  /// assert_eq!(foo.read(2), Some(b'o')); // Option<u8>
  /// assert_eq!(foo.read::<&[u8; 4]>(0), None); // Out of bounds
  /// assert_eq!(foo.read::<&[u8; 2]>(2), None); // Out of bounds
  /// ```
  fn read<'a, Chunk>(&'a self, offset: usize) -> Option<Chunk>
  where
    Chunk: self::Chunk<'a>;

  /// Slice of the source at `range`, or `None` when the range is reversed, ends past the source, or
  /// does not start and end on boundaries. This is analogous to `slice::get(range)`.
  ///
  /// ```rust
  /// use logos::Source;
  ///
  /// let foo = "It was the year when they finally immanentized the Eschaton.";
  /// assert_eq!(<str as Source>::slice(&foo, 51..59), Some("Eschaton"));
  /// ```
  fn slice(&self, range: Range<usize>) -> Option<Self::Slice<'_>>;

  /// The whole source as one slice.
  ///
  /// ```rust
  /// use logos::Source;
  ///
  /// assert_eq!(<str as Source>::as_slice("Eschaton"), "Eschaton");
  /// ```
  fn as_slice(&self) -> Self::Slice<'_>;

  /// Split `slice`, a slice of this source, into its first `at` bytes and the bytes after them.
  ///
  /// Returns `None` when `at` lies past the end of `slice` or, for a `str`, inside a UTF-8 code
  /// point.
  ///
  /// ```rust
  /// use logos::Source;
  ///
  /// assert_eq!(<str as Source>::split_slice("aéz", 3), Some(("aé", "z")));
  /// assert_eq!(<str as Source>::split_slice("aéz", 2), None);
  /// assert_eq!(<str as Source>::split_slice("aéz", 5), None);
  /// ```
  fn split_slice<'a>(slice: Self::Slice<'a>, at: usize) -> Option<SplitSlice<'a, Self>>
  where
    Self: 'a;

  /// First boundary at or after `index`, and never past the end of the source.
  ///
  /// Every index within a byte source is a boundary, so the default returns `index` unless it lies
  /// past the end.
  fn find_boundary(&self, index: usize) -> usize {
    index.min(self.len())
  }

  /// Whether `index` is not past the end of the source and, for a `str`, does not fall inside a
  /// UTF-8 code point.
  fn is_boundary(&self, index: usize) -> bool;
}

impl Source for str {
  type Slice<'a> = &'a Self;

  #[inline]
  fn len(&self) -> usize {
    self.len()
  }

  #[inline]
  fn read<'a, Chunk>(&'a self, offset: usize) -> Option<Chunk>
  where
    Chunk: self::Chunk<'a>,
  {
    self.as_bytes().get(offset..).and_then(Chunk::from_slice)
  }

  #[inline]
  fn slice(&self, range: Range<usize>) -> Option<&Self> {
    self.get(range)
  }

  #[inline]
  fn as_slice(&self) -> &Self {
    self
  }

  #[inline]
  fn split_slice<'a>(slice: &'a Self, at: usize) -> Option<(&'a Self, &'a Self)>
  where
    Self: 'a,
  {
    slice.split_at_checked(at)
  }

  #[inline]
  fn find_boundary(&self, index: usize) -> usize {
    self.ceil_char_boundary(index)
  }

  #[inline]
  fn is_boundary(&self, index: usize) -> bool {
    self.is_char_boundary(index)
  }
}

impl Source for [u8] {
  type Slice<'a> = &'a [u8];

  #[inline]
  fn len(&self) -> usize {
    self.len()
  }

  #[inline]
  fn read<'a, Chunk>(&'a self, offset: usize) -> Option<Chunk>
  where
    Chunk: self::Chunk<'a>,
  {
    self.get(offset..).and_then(Chunk::from_slice)
  }

  #[inline]
  fn slice(&self, range: Range<usize>) -> Option<&[u8]> {
    self.get(range)
  }

  #[inline]
  fn as_slice(&self) -> &[u8] {
    self
  }

  #[inline]
  fn split_slice<'a>(slice: &'a [u8], at: usize) -> Option<(&'a [u8], &'a [u8])>
  where
    Self: 'a,
  {
    slice.split_at_checked(at)
  }

  #[inline]
  fn is_boundary(&self, index: usize) -> bool {
    index <= self.len()
  }
}

impl<T> Source for T
where
  T: Deref,
  <T as Deref>::Target: Source,
{
  type Slice<'a>
    = <T::Target as Source>::Slice<'a>
  where
    T: 'a;

  fn len(&self) -> usize {
    self.deref().len()
  }

  fn read<'a, Chunk>(&'a self, offset: usize) -> Option<Chunk>
  where
    Chunk: self::Chunk<'a>,
  {
    self.deref().read(offset)
  }

  fn slice(&self, range: Range<usize>) -> Option<Self::Slice<'_>> {
    self.deref().slice(range)
  }

  fn as_slice(&self) -> Self::Slice<'_> {
    self.deref().as_slice()
  }

  fn split_slice<'a>(slice: Self::Slice<'a>, at: usize) -> Option<SplitSlice<'a, Self>>
  where
    Self: 'a,
  {
    <T::Target as Source>::split_slice(slice, at)
  }

  fn find_boundary(&self, index: usize) -> usize {
    self.deref().find_boundary(index)
  }

  fn is_boundary(&self, index: usize) -> bool {
    self.deref().is_boundary(index)
  }
}

/// A fixed number of bytes read from a [`Source`] in one step.
///
/// This is implemented for `u8` and for byte array references `&[u8; N]`.
pub trait Chunk<'source>: Sized + Copy + PartialEq + Eq {
  /// Number of bytes in the chunk.
  const SIZE: usize;

  /// The chunk at the start of `bytes`, or `None` when `bytes` is shorter than [`Chunk::SIZE`].
  fn from_slice(bytes: &'source [u8]) -> Option<Self>;
}

impl Chunk<'_> for u8 {
  const SIZE: usize = 1;

  #[inline]
  fn from_slice(bytes: &[u8]) -> Option<Self> {
    bytes.first().copied()
  }
}

impl<'source, const N: usize> Chunk<'source> for &'source [u8; N] {
  const SIZE: usize = N;

  #[inline]
  fn from_slice(bytes: &'source [u8]) -> Option<Self> {
    bytes.first_chunk()
  }
}
