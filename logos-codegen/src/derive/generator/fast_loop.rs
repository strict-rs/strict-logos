use proc_macro2::TokenStream;
use quote::quote;

use super::Generator;
use crate::derive::graph::State;
use crate::derive::graph::StateData;

/// Returns a fast loop implementation if `state` has edges that point back to itself,
/// otherwise return an empty `TokenStream`.
///
/// The fast loop iterates over bytes starting at `offset` while they lead back to `state`. Offset
/// will then be the first offset that transitions away from the current state.
#[allow(
  clippy::single_call_fn,
  reason = "the fast loop is an optional prelude of each state function, emitted only for states with self edges"
)]
pub(super) fn maybe_impl_fast_loop(generator: &mut Generator<'_>, state: State, state_data: &StateData) -> TokenStream {
  let mut self_bits = [false; 256];
  let mut loops = false;
  for &(ref byte_class, next_state) in &state_data.normal {
    if next_state == state {
      loops = true;
      for (bit, edge_bit) in self_bits.iter_mut().zip(byte_class.to_table()) {
        *bit |= edge_bit;
      }
    }
  }

  if !loops {
    return TokenStream::new();
  }

  // Note: Unlike forks, we don't ever fall back to doing normal comparisons - A LUT is always
  // generated for the loop test. Since we read multiple times, its more likely we make back
  // the time spend possibly bringing the lut back into cache. I think it might be better to
  // compare if we are looking for a single byte (i.e. only one comparison operation), but
  // those are rare enough where I don't think its worth the time to optimize it.
  let (ident, loop_mask) = generator.add_test_to_lut(&self_bits);

  quote! {
      #[inline]
      fn loop_test(byte: ::core::primitive::u8) -> ::core::primitive::bool {
          #ident[byte as ::core::primitive::usize] & #loop_mask == 0
      }
      _fast_loop!(lex, loop_test, offset);
  }
}

/// This macro is included with the generated code. It is used to manually unroll the `fast_loop`
/// loop.
#[allow(
  clippy::single_call_fn,
  reason = "the unrolled loop macro is emitted once per lexer, beside the state functions that invoke it"
)]
pub(super) fn fast_loop_macro(unroll_factor: usize) -> TokenStream {
  let index = (0..unroll_factor).collect::<Vec<_>>();

  quote! {
      macro_rules! _fast_loop {
          ($lex:ident, $test:ident, $offset:ident) => {
              // Do one bounds check for multiple bytes till EOF
              'fast_loop: {
                  while let _Option::Some(arr) = $lex.read::<&[::core::primitive::u8; #unroll_factor]>($offset) {
                      #(if $test(arr[#index])   { $offset += #index; break 'fast_loop; })*
                      $offset += #unroll_factor;
                  }

                  while let _Option::Some(byte) = $lex.read::<::core::primitive::u8>($offset) {
                      if $test(byte) { break 'fast_loop; }
                      $offset += 1;
                  }
              }
          };
      }
  }
}
