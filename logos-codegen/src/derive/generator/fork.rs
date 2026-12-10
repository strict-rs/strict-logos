use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::ToTokens as _;
use quote::TokenStreamExt as _;
use quote::quote;

use super::Generator;
use super::byte_to_tokens;
use crate::derive::graph::Comparisons;
use crate::derive::graph::State;
use crate::derive::graph::StateData;
use crate::derive::util::ToIdent as _;

/// Code that reads the next byte and moves to the state its byte class leads to.
///
/// States with more than two outgoing byte classes use a jump table; the others use comparisons.
#[allow(
  clippy::single_call_fn,
  reason = "each state function ends with one fork, which chooses between a jump table and comparisons"
)]
pub(super) fn impl_fork(generator: &mut Generator<'_>, state: State, state_data: &StateData, ignore_self: bool) -> TokenStream {
  if state_data.normal.len() > 2 {
    impl_fork_table(generator, state, state_data, ignore_self)
  } else {
    impl_fork_match(generator, state, state_data, ignore_self)
  }
}

// Generate code for encountering the end of input.
// If we are not in the middle of a token, return None (the iterator is ended)
// If the state has an EOI node, transition to it.
// Otherwise, fall through to later code.
/// Code run at the end of the input.
fn fork_eoi(generator: &Generator<'_>, state: State, state_data: &StateData) -> TokenStream {
  // If we don't have all input, we return `None`
  let mut eoi = TokenStream::default();

  // If the input buffer is a prefix and some transitions are still possible, return None
  if !state_data.normal.is_empty() {
    eoi.append_all(quote! {
        if lex.is_prefix() {
            lex.end(lex.offset());
            return _Option::None
        }
    });
  }

  if state == generator.graph.root() {
    // If we just started lexing and are at the end of input, return None
    eoi.append_all(quote! { if lex.offset() == offset { return _Option::None } });
  }
  if let Some(eoi_state) = state_data.eoi {
    let transition = generator.state_transition(eoi_state);
    eoi.append_all(quote! {
        offset += 1;
        #transition
    });
  }

  eoi
}

/// The condition that one byte class matches `byte`, as comparisons.
#[allow(
  clippy::single_call_fn,
  reason = "a byte class tested by few comparisons is spelled out instead of looked up in a table"
)]
fn comparison_condition(comparisons: Vec<Comparisons>) -> TokenStream {
  let sub_conditions = comparisons.into_iter().map(|cmp| {
    let Comparisons {
      range,
      except,
    } = cmp;
    let start = byte_to_tokens(*range.start());
    let end = byte_to_tokens(*range.end());
    let exceptions = except.into_iter().map(|ex| quote! { && byte != #ex });
    if range.len() == 1 {
      quote! { (byte == #start) }
    } else {
      quote! { (::core::matches!(byte, #start ..= #end) #(#exceptions)*) }
    }
  });

  quote! { #(#sub_conditions) ||* }
}

/// A fork that tests each byte class in turn.
#[allow(
  clippy::single_call_fn,
  reason = "states with at most two byte classes branch on each class in turn"
)]
fn impl_fork_match(generator: &mut Generator<'_>, state: State, state_data: &StateData, ignore_self: bool) -> TokenStream {
  // Generate a match arm for each byte class, with each body being a state transition
  let mut inner_cases = TokenStream::new();
  for &(ref byte_class, next_state) in &state_data.normal {
    if ignore_self && next_state == state {
      continue;
    }

    let comparisons = byte_class.impl_with_cmp();
    let cmp_count: usize = comparisons.iter().map(Comparisons::count_ops).sum();

    let condition = if cmp_count > 2 {
      let (test_ident, test_mask) = generator.add_test_to_lut(&byte_class.to_table());
      quote! { #test_ident[byte as ::core::primitive::usize] & #test_mask != 0 }
    } else {
      comparison_condition(comparisons)
    };
    let transition = generator.state_transition(next_state);
    inner_cases.append_all(quote! {
        if #condition {
            offset += 1;
            #transition
        }
    });
  }

  let eoi = fork_eoi(generator, state, state_data);
  quote! {
      let other = lex.read::<::core::primitive::u8>(offset);
      if let _Option::Some(byte) = other {
          #inner_cases
      } else {
          #eoi
      }
      _take_action!(lex, offset, context, state)
  }
}

/// The state each byte leads to from `state`, leaving out `state` itself when `ignore_self` is set.
#[allow(
  clippy::single_call_fn,
  reason = "the byte-indexed next-state table is computed once before either table representation is emitted"
)]
fn transition_table(state: State, state_data: &StateData, ignore_self: bool) -> [Option<State>; 256] {
  let mut table = [None; 256];
  for &(ref byte_class, next_state) in &state_data.normal {
    if ignore_self && next_state == state {
      continue;
    }
    for byte in byte_class.ranges.iter().flat_map(Clone::clone) {
      if let Some(slot) = table.get_mut(usize::from(byte)) {
        *slot = Some(next_state);
      }
    }
  }
  table
}

/// A fork that looks up the next state in a table indexed by the byte.
#[allow(
  clippy::single_call_fn,
  reason = "states with more than two byte classes jump through a 256-entry table"
)]
fn impl_fork_table(generator: &Generator<'_>, state: State, state_data: &StateData, ignore_self: bool) -> TokenStream {
  let table = transition_table(state, state_data, ignore_self);

  // We need this distinction because the state machine states can be stored directly in the
  // table, while the function calls need a table of enums followed by a match to satisfy the
  // borrow checker (the state function signatures contain lifetimes).
  let body = if generator.config.use_state_machine_codegen {
    let table_elements = table.iter().map(|next| {
      next.map_or_else(
        || quote!(_Option::None),
        |target| {
          let target_value = generator.state_value(target);
          quote!(_Option::Some(#target_value))
        },
      )
    });

    let action = generator.state_action(&quote!(next_state));
    quote! {
        const TABLE: [_Option<LogosState>; 256] = [#(#table_elements),*];
        let next_state = TABLE[byte as ::core::primitive::usize];
        if let _Option::Some(next_state) = next_state {
            offset += 1;
            #action
        }
    }
  } else {
    // Sorted for generated source stability
    let states = table.iter().filter_map(|&next| next).collect::<BTreeSet<_>>();

    let idents = states.iter().map(|target| target.pascal_case().to_ident()).collect::<Vec<_>>();

    let actions = states
      .iter()
      .map(|&target| generator.state_transition(target))
      .collect::<Vec<_>>();

    // Explicit fallthrough to otherwise case later in the function
    let match_body = quote! {
        #(LogosNextState::#idents => { #actions }),*
        LogosNextState::___ => {},
    };

    let table_elements = table
      .iter()
      .map(|next| next.map_or_else(|| quote!(___), |target| target.pascal_case().to_ident().to_token_stream()));

    // Undo the unconditional increment if we don't have a next state
    quote! {
        #[derive(::core::marker::Copy, ::core::clone::Clone)]
        enum LogosNextState {
            ___,
            #(#idents),*
        }
        const TABLE: [LogosNextState; 256] = {
            use LogosNextState::*;
            [ #(#table_elements),* ]
        };
        offset += 1;
        match TABLE[byte as ::core::primitive::usize] {
            #match_body
        }
        offset -= 1;
    }
  };

  let eoi = fork_eoi(generator, state, state_data);

  quote! {
      let other = lex.read::<::core::primitive::u8>(offset);
      if let _Option::Some(byte) = other {
          #body
      } else {
          #eoi
      }
      _take_action!(lex, offset, context, state)
  }
}
