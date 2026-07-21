use std::ops::Range;

use logos::Source;

#[test]
fn reads_text_chunks_at_valid_offsets_and_boundaries() {
  let source = "rust";

  assert_eq!(<str as Source>::read::<u8>(source, 0), Some(b'r'));
  assert_eq!(<str as Source>::read::<&[u8; 2]>(source, 1), Some(b"us"));
  assert_eq!(<str as Source>::read::<&[u8; 2]>(source, 2), Some(b"st"));
  assert_eq!(<str as Source>::read::<&[u8; 4]>(source, 0), Some(b"rust"));
}

#[test]
fn reads_byte_chunks_at_valid_offsets_and_boundaries() {
  let source = b"\x00rust".as_slice();

  assert_eq!(<[u8] as Source>::read::<u8>(source, 0), Some(0));
  assert_eq!(<[u8] as Source>::read::<&[u8; 2]>(source, 1), Some(b"ru"));
  assert_eq!(<[u8] as Source>::read::<&[u8; 2]>(source, 3), Some(b"st"));
  assert_eq!(<[u8] as Source>::read::<&[u8; 5]>(source, 0), Some(b"\x00rust"));
}

#[test]
fn rejects_out_of_bounds_and_overflowing_reads() {
  let text = "rust";
  let bytes = b"rust".as_slice();

  assert_eq!(<str as Source>::read::<u8>(text, text.len()), None);
  assert_eq!(<str as Source>::read::<&[u8; 2]>(text, text.len() - 1), None);
  assert_eq!(<str as Source>::read::<u8>(text, usize::MAX), None);

  assert_eq!(<[u8] as Source>::read::<u8>(bytes, bytes.len()), None);
  assert_eq!(<[u8] as Source>::read::<&[u8; 2]>(bytes, bytes.len() - 1), None);
  assert_eq!(<[u8] as Source>::read::<u8>(bytes, usize::MAX), None);
}

#[test]
fn slices_text_only_at_ordered_utf8_boundaries() {
  let source = "aéz";
  let reversed = Range {
    start: 3, end: 1
  };

  assert_eq!(<str as Source>::slice(source, 1..3), Some("é"));
  assert_eq!(<str as Source>::slice(source, 0..source.len()), Some(source));
  assert_eq!(<str as Source>::slice(source, 3..3), Some(""));
  assert_eq!(<str as Source>::slice(source, reversed), None);
  assert_eq!(<str as Source>::slice(source, 0..source.len() + 1), None);
  assert_eq!(<str as Source>::slice(source, 2..3), None);
  assert_eq!(<str as Source>::slice(source, 1..2), None);
}

#[test]
fn slices_bytes_at_ordered_in_bounds_offsets() {
  let source = b"a\xc3\xa9z".as_slice();
  let reversed = Range {
    start: 3, end: 1
  };

  assert_eq!(<[u8] as Source>::slice(source, 1..3), Some(b"\xc3\xa9".as_slice()));
  assert_eq!(<[u8] as Source>::slice(source, 2..3), Some(b"\xa9".as_slice()));
  assert_eq!(<[u8] as Source>::slice(source, 3..3), Some(b"".as_slice()));
  assert_eq!(<[u8] as Source>::slice(source, reversed), None);
  assert_eq!(<[u8] as Source>::slice(source, 0..source.len() + 1), None);
}

#[test]
fn deref_sources_forward_reads_slices_and_boundaries() {
  let text = String::from("aéz");
  assert_eq!(
    <String as Source>::read::<&[u8; 2]>(&text, 1),
    <str as Source>::read::<&[u8; 2]>(text.as_str(), 1)
  );
  assert_eq!(<String as Source>::slice(&text, 1..3), <str as Source>::slice(text.as_str(), 1..3));
  assert_eq!(
    <String as Source>::is_boundary(&text, 2),
    <str as Source>::is_boundary(text.as_str(), 2)
  );

  let bytes = Vec::from(b"rust");
  assert_eq!(
    <Vec<u8> as Source>::read::<&[u8; 2]>(&bytes, 2),
    <[u8] as Source>::read::<&[u8; 2]>(bytes.as_slice(), 2)
  );
  assert_eq!(
    <Vec<u8> as Source>::slice(&bytes, 1..3),
    <[u8] as Source>::slice(bytes.as_slice(), 1..3)
  );
  assert_eq!(
    <Vec<u8> as Source>::is_boundary(&bytes, bytes.len()),
    <[u8] as Source>::is_boundary(bytes.as_slice(), bytes.len())
  );
}

#[cfg(not(feature = "forbid_unsafe"))]
#[test]
fn unchecked_slices_match_safe_slices_for_valid_ranges() {
  let text = String::from("aéz");
  let bytes = Vec::from(b"rust");

  // SAFETY: `1..3` is ordered, in bounds, and both endpoints are UTF-8 boundaries in `text`.
  let text_unchecked = unsafe { <String as Source>::slice_unchecked(&text, 1..3) };
  assert_eq!(text_unchecked, <String as Source>::slice(&text, 1..3).unwrap());

  // SAFETY: `1..3` is ordered and in bounds for `bytes`.
  let bytes_unchecked = unsafe { <Vec<u8> as Source>::slice_unchecked(&bytes, 1..3) };
  assert_eq!(bytes_unchecked, <Vec<u8> as Source>::slice(&bytes, 1..3).unwrap());
}
