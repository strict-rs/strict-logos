//! `Source` reads chunks and slices only inside its bounds and, for text, on character boundaries.

#[cfg(test)]
mod tests {
  use std::ops::Range;

  use logos::Source;
  use tests::Compared;
  use tests::ensure_observed;

  /// One byte, two overlapping pairs and the whole of a four-byte source.
  type TextChunks = (
    Option<u8>,
    Option<&'static [u8; 2]>,
    Option<&'static [u8; 2]>,
    Option<&'static [u8; 4]>,
  );

  /// One byte, two pairs and the whole of a five-byte source.
  type ByteChunks = (
    Option<u8>,
    Option<&'static [u8; 2]>,
    Option<&'static [u8; 2]>,
    Option<&'static [u8; 5]>,
  );

  /// A byte at the end, a pair across the end and a byte at the largest offset, for text and for
  /// bytes.
  type RejectedReads = [(Option<u8>, Option<&'static [u8; 2]>, Option<u8>); 2];

  /// A pair read, a slice and a boundary answer for text, then the same for bytes.
  type Forwarded = (Option<[u8; 2]>, Option<String>, bool, Option<[u8; 2]>, Option<Vec<u8>>, bool);

  #[test]
  fn reads_text_chunks_at_valid_offsets_and_boundaries() -> Compared<TextChunks> {
    let source = "rust";

    ensure_observed(
      (
        <str as Source>::read::<u8>(source, 0),
        <str as Source>::read::<&[u8; 2]>(source, 1),
        <str as Source>::read::<&[u8; 2]>(source, 2),
        <str as Source>::read::<&[u8; 4]>(source, 0),
      ),
      (Some(b'r'), Some(b"us"), Some(b"st"), Some(b"rust")),
      "text yields the bytes at each offset, up to the whole source",
    )
    .map(drop)
  }

  #[test]
  fn reads_byte_chunks_at_valid_offsets_and_boundaries() -> Compared<ByteChunks> {
    let source = b"\x00rust".as_slice();

    ensure_observed(
      (
        <[u8] as Source>::read::<u8>(source, 0),
        <[u8] as Source>::read::<&[u8; 2]>(source, 1),
        <[u8] as Source>::read::<&[u8; 2]>(source, 3),
        <[u8] as Source>::read::<&[u8; 5]>(source, 0),
      ),
      (Some(0), Some(b"ru"), Some(b"st"), Some(b"\x00rust")),
      "bytes yield the chunk at each offset, up to the whole source",
    )
    .map(drop)
  }

  #[test]
  fn rejects_out_of_bounds_and_overflowing_reads() -> Compared<RejectedReads> {
    let text = "rust";
    let bytes = b"rust".as_slice();

    ensure_observed(
      [
        (
          <str as Source>::read::<u8>(text, text.len()),
          <str as Source>::read::<&[u8; 2]>(text, text.len().saturating_sub(1)),
          <str as Source>::read::<u8>(text, usize::MAX),
        ),
        (
          <[u8] as Source>::read::<u8>(bytes, bytes.len()),
          <[u8] as Source>::read::<&[u8; 2]>(bytes, bytes.len().saturating_sub(1)),
          <[u8] as Source>::read::<u8>(bytes, usize::MAX),
        ),
      ],
      [(None, None, None); 2],
      "a chunk that ends past the source, or starts at an offset that overflows, is not read",
    )
    .map(drop)
  }

  #[test]
  fn slices_text_only_at_ordered_utf8_boundaries() -> Compared<[Option<&'static str>; 7]> {
    // "aéz"
    let source = "a\u{e9}z";
    let reversed = Range {
      start: 3, end: 1
    };

    ensure_observed(
      [
        <str as Source>::slice(source, 1..3),
        <str as Source>::slice(source, 0..source.len()),
        <str as Source>::slice(source, 3..3),
        <str as Source>::slice(source, reversed),
        <str as Source>::slice(source, 0..source.len().saturating_add(1)),
        <str as Source>::slice(source, 2..3),
        <str as Source>::slice(source, 1..2),
      ],
      [Some("\u{e9}"), Some(source), Some(""), None, None, None, None],
      "text is sliced between character boundaries in order, and nowhere else",
    )
    .map(drop)
  }

  #[test]
  fn slices_bytes_at_ordered_in_bounds_offsets() -> Compared<[Option<&'static [u8]>; 5]> {
    let source = b"a\xc3\xa9z".as_slice();
    let reversed = Range {
      start: 3, end: 1
    };

    ensure_observed(
      [
        <[u8] as Source>::slice(source, 1..3),
        <[u8] as Source>::slice(source, 2..3),
        <[u8] as Source>::slice(source, 3..3),
        <[u8] as Source>::slice(source, reversed),
        <[u8] as Source>::slice(source, 0..source.len().saturating_add(1)),
      ],
      [
        Some(b"\xc3\xa9".as_slice()),
        Some(b"\xa9".as_slice()),
        Some(b"".as_slice()),
        None,
        None,
      ],
      "bytes are sliced at any ordered offsets inside the source",
    )
    .map(drop)
  }

  #[test]
  fn deref_sources_forward_reads_slices_and_boundaries() -> Compared<Forwarded> {
    // "aéz"
    let text = String::from("a\u{e9}z");
    let bytes = Vec::from(b"rust");

    ensure_observed(
      (
        <String as Source>::read::<&[u8; 2]>(&text, 1).copied(),
        <String as Source>::slice(&text, 1..3).map(str::to_owned),
        <String as Source>::is_boundary(&text, 2),
        <Vec<u8> as Source>::read::<&[u8; 2]>(&bytes, 2).copied(),
        <Vec<u8> as Source>::slice(&bytes, 1..3).map(<[u8]>::to_vec),
        <Vec<u8> as Source>::is_boundary(&bytes, bytes.len()),
      ),
      (
        <str as Source>::read::<&[u8; 2]>(text.as_str(), 1).copied(),
        <str as Source>::slice(text.as_str(), 1..3).map(str::to_owned),
        <str as Source>::is_boundary(text.as_str(), 2),
        <[u8] as Source>::read::<&[u8; 2]>(bytes.as_slice(), 2).copied(),
        <[u8] as Source>::slice(bytes.as_slice(), 1..3).map(<[u8]>::to_vec),
        <[u8] as Source>::is_boundary(bytes.as_slice(), bytes.len()),
      ),
      "an owning source answers as the text or bytes it dereferences to",
    )
    .map(drop)
  }
}
