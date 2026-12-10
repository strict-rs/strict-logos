use proc_macro2::TokenStream;
use quote::quote;

use super::Generator;
use crate::derive::leaf::Callback;
use crate::derive::leaf::Leaf;
use crate::derive::leaf::VariantKind;

/// This function generates the code responsible for calling user callbacks and returning
/// an enum variant to the caller of [`Logos::lex`].
/// Its return value is placed into the generated code whenever a match is encountered.
/// The `leaf` parameter is the leaf node that was matched.
#[allow(
  clippy::single_call_fn,
  reason = "each leaf becomes one arm of `_get_action`, built by mapping the leaves through this function"
)]
pub(super) fn generate_callback(generator: &Generator<'_>, leaf: &Leaf) -> TokenStream {
  let name = generator.name;
  let this = generator.this;
  let src_lt = generator.source_lifetime;

  let callback_op = leaf.callback.as_ref().map(|cb| match *cb {
    Callback::Label(ref ident) => quote!(#ident(lex)),
    Callback::Inline(ref inline_callback) => {
      let arg = &inline_callback.arg;
      let body = &inline_callback.body;

      quote! {{
          let #arg = lex;
          #body
      }}
    }
  });

  // Finally, based on both the kind of variant and the
  // presence / absence of a callback, implement the leaf.
  match leaf.kind {
    VariantKind::Skip => callback_op.map_or_else(
      || quote!(CallbackResult::Skip),
      |cb| {
        quote! {
            let cb_result = #cb;
            let srv = SkipRetVal::<#src_lt, #this>::construct(cb_result);
            CallbackResult::from(srv)
        }
      },
    ),
    VariantKind::Unit(ref ident) => callback_op.map_or_else(
      || quote!(CallbackResult::Emit(#name::#ident)),
      |cb| {
        quote! {
            let cb_result = #cb;
            CallbackRetVal::<#src_lt, (), #this>::construct(cb_result, |()| #name::#ident)
        }
      },
    ),
    VariantKind::Value(ref ident, ref ret_type) => callback_op.map_or_else(
      || {
        quote! {
            let token = #name::#ident(lex.slice());
            CallbackResult::Emit(token)
        }
      },
      |cb| {
        quote! {
            let cb_result = #cb;
            CallbackRetVal::<#src_lt, #ret_type, #this>::construct(cb_result, #name::#ident)
        }
      },
    ),
  }
}

/// This function generates the `_take_action` macro. This macro is called when there are no more
/// transitions to follow. It calls the `_get_action` function, which tells the state machine
/// what to do next, and applies that action to the state machine's internal state.
#[allow(
  clippy::single_call_fn,
  reason = "the `_take_action` macro is emitted once per lexer and differs between the two code generators"
)]
pub(super) fn take_action_macro(generator: &Generator<'_>) -> TokenStream {
  // This is the code block used to transition the lexer to a new state
  let state_ident = generator.state_value(generator.graph.root());
  let restart_lex = if generator.config.use_state_machine_codegen {
    quote! { $state = #state_ident; continue; }
  } else {
    quote! { return #state_ident($lex, $offset, $context); }
  };

  quote! {
      macro_rules! _take_action {
          ($lex:ident, $offset:ident, $context:ident, $state:ident) => {{
              let action = _get_action($lex, $offset, $context);
              match action {
                  CallbackResult::Emit(tok) => {
                      return _Option::Some(_Result::Ok(tok));
                  },
                  CallbackResult::Skip => {
                      $lex.trivia();
                      $offset = $lex.offset();
                      $context = _Option::None;
                      #restart_lex
                  },
                  CallbackResult::Error(err) => {
                      return _Option::Some(_Result::Err(err));
                  },
                  CallbackResult::DefaultError => {
                      return _Option::Some(_Result::Err(_make_error($lex)));
                  },
              }
          }}
      }
  }
}
