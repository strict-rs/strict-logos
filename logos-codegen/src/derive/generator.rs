//! Rendering of the lexer graph into the body of `Logos::lex`.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use fast_loop::fast_loop_macro;
use proc_macro2::TokenStream;
use quote::quote;
use syn::Ident;

use crate::derive::graph::Graph;
use crate::derive::graph::State;
use crate::derive::graph::StateData;
use crate::derive::graph::StateType;
use crate::derive::leaf::Callback;
use crate::derive::leaf::InlineCallback;
use crate::derive::leaf::LeafId;
use crate::derive::util::ToIdent as _;

/// Fast loops over states that loop to themselves.
mod fast_loop;
/// Byte forks out of a state.
mod fork;
/// Callbacks and the action taken after a match.
mod leaf;

/// Options for the code generation.
pub(super) struct Config {
  /// Generate one loop over a state enum instead of one function per state.
  pub(super) use_state_machine_codegen: bool,
}

/// Renders a [`Graph`] into the body of `Logos::lex`.
pub(super) struct Generator<'a> {
  /// Configuration for the code generation
  config:          Config,
  /// Name of the type we are implementing the `Logos` trait for
  name:            &'a Ident,
  /// Name of the type with any generics it might need
  this:            &'a TokenStream,
  /// Lifetime of the lexer source
  source_lifetime: &'a TokenStream,
  /// All lifetime bounds needed to create nested items
  lifetime_bounds: &'a TokenStream,
  /// Reference to the graph with all the nodes
  graph:           &'a Graph,
  /// Callback for the default error type
  error_callback:  Option<&'a Callback>,
  /// Lookup table and bit assigned to each byte set tested through a table.
  loop_masks:      BTreeMap<[bool; 256], (usize, u8)>,
  /// Lookup tables holding the byte sets, eight per table.
  luts:            Vec<[u8; 256]>,
  /// Bit for the next byte set in the last table, or zero when the next set needs a new table.
  next_mask:       u8,
}

impl<'a> Generator<'a> {
  /// A generator for `graph` implementing `Logos` for `this`.
  #[allow(
    clippy::single_call_fn,
    reason = "construction gathers the seven inputs of code generation into one value once per derive"
  )]
  pub(super) const fn new(
    config: Config,
    name: &'a Ident,
    this: &'a TokenStream,
    source_lifetime: &'a TokenStream,
    lifetime_bounds: &'a TokenStream,
    graph: &'a Graph,
    error_callback: Option<&'a Callback>,
  ) -> Self {
    Generator {
      config,
      name,
      this,
      source_lifetime,
      lifetime_bounds,
      graph,
      error_callback,
      loop_masks: BTreeMap::new(),
      luts: Vec::new(),
      next_mask: 0,
    }
  }

  /// Generates the implementation (body) of the [`Logos::lex`] function
  pub(super) fn generate(&mut self) -> TokenStream {
    let graph = self.graph;
    let states = graph.states().collect::<Vec<_>>();
    let states_rendered = states
      .iter()
      .map(|&(state, state_data)| self.generate_state(state, state_data))
      .collect::<Vec<_>>();

    let init_state = self.state_ident(self.graph.root());
    let mut all_idents_pascal = states
      .iter()
      .map(|&(state, _)| state.pascal_case().to_ident())
      .collect::<Vec<_>>();
    // Preserve lexical enum declaration order for generated source stability.
    all_idents_pascal.sort_unstable();

    let leaves_pascal = (0..self.graph.leaves().len())
      .map(|index| leaf_pascal(LeafId(index)))
      .collect::<Vec<_>>();

    let make_token_fn = self.make_token_fn();
    let fast_loop_macro = fast_loop_macro(8);
    let take_action_macro = leaf::take_action_macro(self);
    let loop_luts = self.render_luts();

    let common = quote! {
            #fast_loop_macro
            #take_action_macro
            #loop_luts
            #make_token_fn
            #[derive(::core::clone::Clone, ::core::marker::Copy)]
            enum LogosLeaf {
                #(#leaves_pascal),*
            }
    };

    if self.config.use_state_machine_codegen {
      quote! {
          #common
          #[derive(::core::clone::Clone, ::core::marker::Copy)]
          enum LogosState {
              #(#all_idents_pascal),*
          }
          let mut state = LogosState::#init_state;
          let mut offset = lex.offset();
          let mut context: _Option<LogosLeaf> = _Option::None;
          loop {
              match state {
                  #(#states_rendered)*
              }
          }
      }
    } else {
      quote! {
          #common
          #(#states_rendered)*
          #init_state(lex, lex.offset(), _Option::None)
      }
    }
  }

  /// Identifier of `state`: a variant of `LogosState` or the name of the state's function.
  fn state_ident(&self, state: State) -> Ident {
    if self.config.use_state_machine_codegen {
      state.pascal_case().to_ident()
    } else {
      state.snake_case().to_ident()
    }
  }

  // Generates the definition for the `_make_error` function. Its body can be
  // changed using the `callback` argument of the `error` attribute.
  // Otherwise, it defaults to the `Default::default()`value.
  //
  // Also generates the `_get_action` function. This function commits the current token and uses
  // the context to create a new Self instance (or an error if the context is empty).
  /// The `_make_error` and `_get_action` functions shared by every state.
  fn make_token_fn(&self) -> TokenStream {
    let this = self.this;
    let src_lt = self.source_lifetime;
    let lt_bounds = self.lifetime_bounds;

    let leaf_bodies = self
      .graph
      .leaves()
      .iter()
      .map(|leaf| leaf::generate_callback(self, leaf))
      .collect::<Vec<_>>();
    let leaf_indices = (0..self.graph.leaves().len())
      .map(|index| leaf_pascal(LeafId(index)))
      .collect::<Vec<_>>();

    let error_body = self.error_callback.map_or_else(
      || {
        quote! {
            <<#this as Logos<#src_lt>>::Error as ::core::default::Default>::default()
        }
      },
      |callback| match *callback {
        Callback::Label(ref label) => quote! {
            let error = #label(lex);
            error.into()
        },
        Callback::Inline(InlineCallback {
          ref arg,
          ref body,
          ..
        }) => quote! {
            let #arg = lex;
            let error = { #body };
            error.into()
        },
      },
    );

    quote! {
        #[inline]
        fn _make_error #lt_bounds (lex: &mut _Lexer<#src_lt, #this>) -> <#this as Logos<#src_lt>>::Error {
            #error_body
        }
        #[inline]
        fn _get_action #lt_bounds (lex: &mut _Lexer<#src_lt, #this>, offset: ::core::primitive::usize, context: _Option<LogosLeaf>)
            -> CallbackResult<#src_lt, #this>
        {
            if context.is_none() {
                lex.end_to_boundary(offset.max(lex.offset() + 1));
            }
            if !lex.commit() {
                return CallbackResult::Error(_make_error(lex));
            }
            match context {
                _Option::None => CallbackResult::Error(_make_error(lex)),
                #(_Option::Some(LogosLeaf::#leaf_indices) => {
                    #leaf_bodies
                }),*
            }
        }
    }
  }

  /// Generates the code to transition to a state.
  fn state_transition(&self, state: State) -> TokenStream {
    self.state_action(&self.state_value(state))
  }

  /// Generates the code to transition to a state stored in an identifier
  fn state_action(&self, state_ident: &TokenStream) -> TokenStream {
    if self.config.use_state_machine_codegen {
      quote! { state = #state_ident; continue; }
    } else {
      quote! { return #state_ident(lex, offset, context); }
    }
  }

  /// Generates the code to quote a state's representation
  fn state_value(&self, state: State) -> TokenStream {
    let state_ident = self.state_ident(state);
    if self.config.use_state_machine_codegen {
      quote!(LogosState::#state_ident)
    } else {
      quote!(#state_ident)
    }
  }

  /// Generates the body of a state. This is a match statement over
  /// the next byte, which determines the next state.
  ///
  /// It also instantiates the relevant leaf, if `state` has a context.
  ///
  /// In state machine codegen, the body is wrapped in a match arm for the
  /// `state`'s variant. In tail-call codegen, the body is inside
  /// `state`'s function.
  fn generate_state(&mut self, state: State, state_data: &StateData) -> TokenStream {
    // If we are in a match state, update the current token to
    // end at the current offset - 1.
    // The 1 comes from the 1 byte delayed match behavior
    // of the regex-automata crate.
    let setup = match state_data.state_type {
      StateType {
        early: Some(idx), ..
      } => {
        let leaf = leaf_pascal(idx);
        quote! {
            lex.end(offset);
            context = _Option::Some(LogosLeaf::#leaf);
        }
      }
      StateType {
        accept: Some(idx), ..
      } => {
        let leaf = leaf_pascal(idx);
        quote! {
            lex.end(offset - 1);
            context = _Option::Some(LogosLeaf::#leaf);
        }
      }
      StateType {
        ..
      } => quote!(),
    };

    let fast_loop = fast_loop::maybe_impl_fast_loop(self, state, state_data);
    let fork = fork::impl_fork(self, state, state_data, true);

    // Wrap body in a match arm or function depending on the current codegen
    let this_ident = self.state_ident(state);
    if self.config.use_state_machine_codegen {
      quote! {
          LogosState::#this_ident => {
              #fast_loop
              #setup
              #fork
          }
      }
    } else {
      let this = self.this;
      let src_lt = self.source_lifetime;
      let lt_bounds = self.lifetime_bounds;
      quote! {
          fn #this_ident #lt_bounds (lex: &mut _Lexer<#src_lt, #this>, mut offset: ::core::primitive::usize, mut context: _Option<LogosLeaf>)
              -> _Option<_Result<#this, <#this as Logos<#src_lt>>::Error>> {
              #fast_loop
              #setup
              #fork
          }
      }
    }
  }

  /// Return the identifier and bit mask used to reference a LUT containing a bit mask. The bit
  /// mask is generated to match the byte set `bits`.
  fn add_test_to_lut(&mut self, bits: &[bool; 256]) -> (Ident, u8) {
    let (table, mask) = match self.loop_masks.entry(*bits) {
      Entry::Occupied(entry) => *entry.get(),
      Entry::Vacant(entry) => {
        if self.next_mask == 0 {
          self.luts.push([0; 256]);
          self.next_mask = 1;
        }
        let mask = self.next_mask;
        let table = self.luts.len().saturating_sub(1);
        if let Some(lut) = self.luts.last_mut() {
          set_bits(lut, bits, mask);
        }
        // After the eighth set the mask shifts out to zero, so the next set starts a new table.
        self.next_mask = mask.wrapping_shl(1);
        *entry.insert((table, mask))
      }
    };

    (table_ident(table), mask)
  }

  /// Render the bit tables as byte table constants into a `TokenStream`.
  fn render_luts(&self) -> TokenStream {
    let decls = self.luts.iter().enumerate().map(|(lut_idx, byte_arr)| {
      let ident = table_ident(lut_idx);
      quote! { const #ident: [::core::primitive::u8; 256] = [#(#byte_arr),*]; }
    });

    quote! { #(#decls)* }
  }
}

/// Set `mask` in every entry of `lut` whose byte is in `bits`.
#[allow(
  clippy::single_call_fn,
  reason = "setting one bit across a table keeps the table bookkeeping of `add_test_to_lut` flat"
)]
fn set_bits(lut: &mut [u8; 256], bits: &[bool; 256], mask: u8) {
  for (entry, _) in lut.iter_mut().zip(bits).filter(|&(_, &bit)| bit) {
    *entry |= mask;
  }
}

/// Returns the identifier used to access the `index`th LUT.
fn table_ident(index: usize) -> Ident {
  format!("_TABLE_{index}").to_ident()
}

/// Variant of `LogosLeaf` for the leaf `id`.
fn leaf_pascal(id: LeafId) -> Ident {
  format!("Leaf{}", id.0).to_ident()
}

/// Expands to a `match` that quotes the listed bytes as byte literals and every other byte as a
/// number.
macro_rules! match_quote {
    ($source:expr; $($byte:tt,)* ) => {match $source {
        $( $byte => quote!($byte), )*
        byte => quote!(#byte),
    }}
}

/// Converts a byte to a byte literal that can be used to match it
fn byte_to_tokens(byte: u8) -> TokenStream {
  match_quote! {
      byte;
      b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9',
      b'a', b'b', b'c', b'd', b'e', b'f', b'g', b'h', b'i', b'j',
      b'k', b'l', b'm', b'n', b'o', b'p', b'q', b'r', b's', b't',
      b'u', b'v', b'w', b'x', b'y', b'z',
      b'A', b'B', b'C', b'D', b'E', b'F', b'G', b'H', b'I', b'J',
      b'K', b'L', b'M', b'N', b'O', b'P', b'Q', b'R', b'S', b'T',
      b'U', b'V', b'W', b'X', b'Y', b'Z',
      b'!', b'@', b'#', b'$', b'%', b'^', b'&', b'*', b'(', b')',
      b'{', b'}', b'[', b']', b'<', b'>', b'-', b'=', b'_', b'+',
      b':', b';', b',', b'.', b'/', b'?', b'|', b'"', b'\'', b'\\',
  }
}
