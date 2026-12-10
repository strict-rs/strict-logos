//! Queries over the dense DFA that the graph is built from.

use core::fmt;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::iter;

use regex_automata::dfa::Automaton as _;
use regex_automata::dfa::dense::DFA;
use regex_automata::util::primitives::StateID;

use super::ByteClass;
use crate::derive::leaf::LeafId;

/// The dense DFA type that owns its transition table.
pub(super) type OwnedDFA = DFA<Vec<u32>>;

/// Returns an iterator over the matching patterns of a given dfa state. Returns leaf ids in
/// ascending order.
pub(super) fn iter_matches(state_id: StateID, dfa: &OwnedDFA) -> impl Iterator<Item = LeafId> + '_ {
  let num_matches = if dfa.is_match_state(state_id) {
    dfa.match_len(state_id)
  } else {
    0
  };

  (0..num_matches).map(move |match_idx| LeafId::from(dfa.match_pattern(state_id, match_idx)))
}

/// The bytes that lead from `state` to each live state, by target.
pub(super) fn dfa_edges(dfa: &OwnedDFA, state: StateID) -> BTreeMap<StateID, ByteClass> {
  let mut edges = BTreeMap::<StateID, ByteClass>::new();
  for byte in u8::MIN..=u8::MAX {
    let next = dfa.next_state(state, byte);
    // The dead state has no edges worth recording.
    if next.as_usize() != 0 {
      edges.entry(next).or_insert_with(ByteClass::new).add_byte(byte);
    }
  }
  edges
}

/// This utility function returns every state accessible by the dfa
/// from a root state. Returns the states in ascending order.
pub(super) fn get_states(dfa: &OwnedDFA, root: StateID) -> impl Iterator<Item = StateID> {
  let mut states = BTreeSet::from([root]);
  let mut explore_stack = vec![root];
  while let Some(state) = explore_stack.pop() {
    // Children in order of input byte, then the end of input; duplicates are skipped below.
    let children = (0..=u8::MAX)
      .map(|byte| dfa.next_state(state, byte))
      .chain(iter::once(dfa.next_eoi_state(state)));
    for child in children {
      if states.insert(child) {
        explore_stack.push(child);
      }
    }
  }

  states.into_iter()
}

/// The states of a DFA reachable from its start, each with the leaves it matches and its
/// transitions.
pub(super) struct DfaDisplay<'dfa> {
  /// The DFA.
  pub(super) dfa:  &'dfa OwnedDFA,
  /// Its anchored start state, if it has one for every input.
  pub(super) root: Option<StateID>,
}

impl fmt::Display for DfaDisplay<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let Some(root) = self.root else {
      return f.write_str("no universal start state");
    };

    for state in get_states(self.dfa, root) {
      write!(f, "{}", state.as_usize())?;
      for leaf_id in iter_matches(state, self.dfa) {
        write!(f, " match({})", leaf_id.0)?;
      }
      writeln!(f)?;
      for (target, bytes) in dfa_edges(self.dfa, state) {
        writeln!(f, "  {bytes} => {}", target.as_usize())?;
      }
      let eoi = self.dfa.next_eoi_state(state);
      if eoi.as_usize() != 0 {
        writeln!(f, "  EOI => {}", eoi.as_usize())?;
      }
    }

    Ok(())
  }
}
