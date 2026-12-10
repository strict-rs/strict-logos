//! The state machine graph built from the leaves.

use std::array;
use std::ascii::escape_default;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::fmt;
use std::mem;
use std::ops::RangeInclusive;

use dfa_util::DfaDisplay;
use dfa_util::OwnedDFA;
use dfa_util::dfa_edges;
use dfa_util::get_states;
use dfa_util::iter_matches;
use regex_automata::Anchored;
use regex_automata::MatchKind;
use regex_automata::dfa::Automaton as _;
use regex_automata::dfa::StartKind;
use regex_automata::dfa::dense::DFA;
use regex_automata::nfa::thompson::NFA;
use regex_automata::util::primitives::StateID;

use crate::derive::leaf::Leaf;
use crate::derive::leaf::LeafId;

/// Queries over the dense DFA that the graph is built from.
mod dfa_util;

/// A configuration used to construct a graph
#[derive(Clone, Copy, Debug)]
pub(super) struct Config {
  /// When true, the graph should only allow matching valid UTF-8 sequences of bytes.
  pub(super) utf8_mode: bool,
}

/// A problem with the leaves that the graph cannot represent.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum GraphError {
  /// Error when the DFA is missing a universal start state
  NoUniversalStart,

  /// Error when a leaf can match the empty string
  EmptyMatch(LeafId),

  /// Disambiguation error when a DFA state matches
  /// two (or more) leaves with the same priority
  Disambiguation(Vec<LeafId>),
}

/// This type holds information about a given [`State`]. Namely, whether
/// it is a match state for a leaf or not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct StateType {
  /// If non-None, this state matches this leaf, and the match extends from the start offset
  /// up to (but not including) the most recently read byte.
  pub(super) accept: Option<LeafId>,
  /// If non-None, this state matches this leaf, and the match extends from the start offset
  /// through the most recently read byte.
  pub(super) early:  Option<LeafId>,
}

impl StateType {
  /// Collapse the `early` and `accept` fields into a single field, if either is set. (Priority
  /// is given to `early`.)
  pub(super) fn early_or_accept(&self) -> Option<LeafId> {
    self.early.or(self.accept)
  }
}

/// This type uniquely identifies the state of the Logos state machine.
/// It is an index into the `states` field of the [`Graph`] struct.
#[derive(Copy, Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct State(usize);

impl fmt::Display for State {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "state{}", self.0)
  }
}

impl State {
  /// The dense index of this state.
  #[cfg(any(feature = "debug", test))]
  pub(super) const fn index(self) -> usize {
    self.0
  }

  /// The name of this state in generated type names.
  pub(super) fn pascal_case(self) -> String {
    format!("State{}", self.0)
  }

  /// The name of this state in generated function names.
  pub(super) fn snake_case(self) -> String {
    format!("{self}")
  }
}

/// This struct includes all information attached to a [`State`] without duplicating its dense
/// index in the owning [`Graph`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct StateData {
  /// The type of the [`State`] object this struct defines
  pub(super) state_type: StateType,
  /// The "normal" transitions (those that consume a byte of input) from this state to another
  /// state, ordered by target state.
  pub(super) normal:     Vec<(ByteClass, State)>,
  /// The "eoi" transition (the transition taken if this state immediately precedes the end of
  /// the input), if any.
  pub(super) eoi:        Option<State>,
  /// States that can transition to this state. Only filled while the graph is being optimized.
  pub(super) backward:   BTreeSet<State>,
}

impl StateData {
  /// An iterator over all [`State`] objects directly reachable from this state
  fn iter_children(&self) -> impl Iterator<Item = State> + '_ {
    self.normal.iter().map(|&(_, target)| target).chain(self.eoi)
  }

  /// Use `edges` as the normal transitions, in target order for generated code stability.
  fn set_normal_edges(&mut self, edges: BTreeMap<State, ByteClass>) {
    self.normal = edges.into_iter().map(|(target, bytes)| (bytes, target)).collect();
  }

  /// Rewrite every outgoing edge through the canonical state map.
  fn rewrite_edges(&mut self, rewrites: &BTreeMap<State, State>) {
    let mut rewritten = BTreeMap::<State, ByteClass>::new();

    for (byte_class, target) in mem::take(&mut self.normal) {
      // Merging into an empty class yields the same canonical ranges as the class itself.
      rewritten
        .entry(remap_state(target, rewrites))
        .or_insert_with(ByteClass::new)
        .merge(&byte_class);
    }

    self.set_normal_edges(rewritten);
    self.eoi = self.eoi.map(|target| remap_state(target, rewrites));
  }

  /// Determine if there is a byte that doesn't have a next state (is an error) for this state.
  fn can_error(&self) -> bool {
    let mut covered_ranges = self
      .normal
      .iter()
      .flat_map(|edge| edge.0.ranges.iter().cloned())
      .collect::<Vec<_>>();
    covered_ranges.sort_unstable_by_key(|range| *range.start());

    // The lowest byte not yet known to have a next state; 256 once every byte has one.
    let mut next_uncovered = 0_u16;
    for range in covered_ranges {
      if u16::from(*range.start()) > next_uncovered {
        return true;
      }
      next_uncovered = next_uncovered.max(u16::from(*range.end()).saturating_add(1));
    }

    u8::try_from(next_uncovered).is_ok()
  }
}

impl fmt::Display for StateData {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "StateData(")?;
    if let Some(leaf_id) = self.state_type.accept {
      write!(f, "accept({}) ", leaf_id.0)?;
    }
    if let Some(leaf_id) = self.state_type.early {
      write!(f, "early({}) ", leaf_id.0)?;
    }
    write!(f, ")")?;
    if f.alternate() {
      writeln!(f, " {{")?;
      for &(ref bytes, state) in &self.normal {
        writeln!(f, "  {bytes} => {state}")?;
      }
      if let Some(eoi_state) = self.eoi {
        writeln!(f, "  EOI => {eoi_state}")?;
      }
      write!(f, "}}")?;
    }
    Ok(())
  }
}

/// This struct represents a subset of the possible bytes x00 through xFF
///
/// If bytes are added in ascending order (which they are by the graph module), then the ranges are
/// guaranteed to be sorted, non-overlapping, and separated by at least one non-matching byte.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ByteClass {
  /// The ranges of bytes in the class.
  pub(super) ranges: Vec<RangeInclusive<u8>>,
}

impl ByteClass {
  /// Create a new empty [`ByteClass`] that doesn't match any bytes.
  const fn new() -> Self {
    Self {
      ranges: Vec::new()
    }
  }

  /// Add the `byte` to the set of bytes that are included in this class
  fn add_byte(&mut self, byte: u8) {
    if let Some(last) = self.ranges.last_mut()
      && last.end().checked_add(1) == Some(byte)
    {
      *last = *last.start()..=byte;
      return;
    }

    self.ranges.push(byte..=byte);
  }

  /// Whether each byte is in the class, indexed by byte.
  pub(super) fn to_table(&self) -> [bool; 256] {
    array::from_fn(|index| u8::try_from(index).is_ok_and(|byte| self.ranges.iter().any(|range| range.contains(&byte))))
  }

  /// Add every byte of `other` to this class.
  pub(super) fn merge(&mut self, other: &Self) {
    let my_table = self.to_table();
    let other_table = other.to_table();
    self.ranges.clear();
    for (byte, (mine, theirs)) in (u8::MIN..=u8::MAX).zip(my_table.into_iter().zip(other_table)) {
      if mine || theirs {
        self.add_byte(byte);
      }
    }
  }

  /// Implement this [`ByteClass`] using a list of [`Comparisons`].
  pub(super) fn impl_with_cmp(&self) -> Vec<Comparisons> {
    let mut ranges: Vec<Comparisons> = Vec::new();
    for next_range in &self.ranges {
      if let Some(comparisons) = ranges.last_mut()
        && comparisons.try_extend_one_byte_gap(next_range)
      {
        continue;
      }

      ranges.push(Comparisons {
        range:  next_range.clone(),
        except: Vec::new(),
      });
    }

    ranges
  }
}

impl fmt::Display for ByteClass {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let separator = if f.alternate() { "\n" } else { "|" };
    for (idx, range) in self.ranges.iter().enumerate() {
      if idx > 0 {
        f.write_str(separator)?;
      }
      if range.start() == range.end() {
        write!(f, "{}", escape_default(*range.start()))?;
      } else {
        write!(f, "{}..={}", escape_default(*range.start()), escape_default(*range.end()))?;
      }
    }

    Ok(())
  }
}

/// This struct represents a contiguous range with an optional list of isolated holes.
///
/// This struct exists because, for example,
///
/// `matches!(byte, 5..=10 | 12..=16)`
///
/// can be implemented more efficiently as
///
/// `(byte >= 5 && byte <= 16 && byte != 11)`
///
/// than
///
/// `(byte < 5 || byte > 10) && (byte < 12 || byte > 16)`
///
/// and the Rust compiler does not always do this for more complex ranges.
pub(super) struct Comparisons {
  /// The bytes from the first to the last byte matched.
  pub(super) range:  RangeInclusive<u8>,
  /// The bytes inside `range` that are not matched.
  pub(super) except: Vec<u8>,
}

impl Comparisons {
  /// Extend this comparison across exactly one omitted byte.
  fn try_extend_one_byte_gap(&mut self, next_range: &RangeInclusive<u8>) -> bool {
    let Some(gap) = self.range.end().checked_add(1) else {
      return false;
    };
    if gap.checked_add(1) != Some(*next_range.start()) {
      return false;
    }

    let start = *self.range.start();
    self.range = start..=*next_range.end();
    self.except.push(gap);

    true
  }

  /// The number of comparison operations needed to test a byte.
  #[allow(
    clippy::single_call_fn,
    reason = "the operation count decides whether a fork tests a byte class by comparisons or through a table"
  )]
  pub(super) fn count_ops(&self) -> usize {
    let bounds = if self.range.start() == self.range.end() {
      // Implement with a single == operation
      1
    } else {
      // Only have to check limits that aren't enforced by the type itself
      [*self.range.start() > u8::MIN, *self.range.end() < u8::MAX]
        .into_iter()
        .filter(|&checked| checked)
        .count()
    };
    // One extra != operation for each exception
    bounds.saturating_add(self.except.len())
  }
}

/// This struct represents a complete state machine graph. The semantic are as follows.
///
/// Execution starts in the state indicated by the `root` field. To transition to a new state, the
/// executor reads a byte from the input, and then proceeds to a new state according to the current
/// states transitions (taking the EOI transition if there are no more bytes to read). Whenever the
/// executor reaches a state with a [`StateType::accept`] leaf, it should save the current offset -
/// 1 into the input. When the executor reads an input byte (or EOI) that has no corresponding
/// transition, it should return a match on the leaf indicated by its context, using the span of
/// the input from where it began the match state to the saved offset.
#[derive(Debug)]
pub(super) struct Graph {
  /// The leaves used to construct the graph
  leaves: Vec<Leaf>,
  /// The dfa used to construct the graph
  dfa:    OwnedDFA,
  /// The states (and edges, within [`StateData`]), that make up the graph
  states: Vec<StateData>,
  /// The initial state (root) of the graph
  root:   State,
  /// Any disambiguation errors encountered when constructing the graph
  errors: Vec<GraphError>,
}

impl Graph {
  /// Get the root (initial) state of the graph
  pub(super) const fn root(&self) -> State {
    self.root
  }

  /// Iterate over every state and its data in dense index order.
  pub(super) fn states(&self) -> impl ExactSizeIterator<Item = (State, &StateData)> + DoubleEndedIterator + '_ {
    self
      .states
      .iter()
      .enumerate()
      .map(|(index, state_data)| (State(index), state_data))
  }

  /// Mutably iterate over every state and its data in dense index order.
  fn states_mut(&mut self) -> impl ExactSizeIterator<Item = (State, &mut StateData)> + DoubleEndedIterator + '_ {
    self
      .states
      .iter_mut()
      .enumerate()
      .map(|(index, state_data)| (State(index), state_data))
  }

  /// Get a reference to the [`StateData`] corresponding to a state of this graph.
  pub(super) fn get_state(&self, state: State) -> Option<&StateData> {
    self.states.get(state.0)
  }

  /// Get a reference to the leaf corresponding to a leaf identifier of this graph.
  pub(super) fn get_leaf(&self, leaf: LeafId) -> Option<&Leaf> {
    self.leaves.get(leaf.0)
  }

  /// Get a reference to the leaves used to generate this graph
  pub(super) fn leaves(&self) -> &[Leaf] {
    &self.leaves
  }

  /// The DFA used to generate this graph, rendered state by state from its anchored start.
  pub(super) fn dfa_display(&self) -> impl fmt::Display + '_ {
    DfaDisplay {
      dfa:  &self.dfa,
      root: self.dfa.universal_start_state(Anchored::Yes),
    }
  }

  /// Iterate over all the disambiguation errors encountered while generating this graph
  pub(super) fn errors(&self) -> impl Iterator<Item = &GraphError> + '_ {
    self.errors.iter()
  }

  /// Construct a context-free graph from a set of [`Leaf`] objects and a [`Config`].
  /// Context-free means that the most recently matched leaf is not inherent to the current state,
  /// and must be tracked separately by the matching engine. This is simpler because it means that
  /// the graph's states correspond 1:1 with the DFA's states, but it means you can't statically
  /// dispatch the leaf handlers.
  #[allow(
    clippy::single_call_fn,
    reason = "the graph of all leaves is built once per derive, after every pattern has compiled"
  )]
  pub(super) fn new(leaves: Vec<Leaf>, config: Config) -> Result<Self, String> {
    let hirs = leaves.iter().map(|leaf| leaf.pattern.hir()).collect::<Vec<_>>();

    let nfa_config = NFA::config().shrink(true).utf8(config.utf8_mode);
    let nfa = NFA::compiler()
      .configure(nfa_config)
      .build_many_from_hir(&hirs)
      .map_err(|err| format!("Logos encountered an error compiling the NFA for this regex: {err}"))?;

    let dfa_config = DFA::config()
      .accelerate(false)
      // Turning byte classes on makes compilation go faster but makes the DFA
      // representation harder to interpret
      .byte_classes(!cfg!(feature = "debug"))
      // I wasn't able to see a performance difference with this on, but it did
      // make compiling the dfa in a large project take ~15 sec, so leaving it off
      .minimize(false)
      .match_kind(MatchKind::All)
      .start_kind(StartKind::Anchored);
    let dfa = DFA::builder()
      .configure(dfa_config)
      .build_from_nfa(&nfa)
      .map_err(|err| format!("Logos encountered an error compiling the DFA for this regex: {err}"))?;

    let mut graph = Self {
      leaves,
      dfa,
      states: Vec::new(),
      root: State(0),
      errors: Vec::new(),
    };

    let Some(start_id) = graph.dfa.universal_start_state(Anchored::Yes) else {
      graph.errors.push(GraphError::NoUniversalStart);
      return Ok(graph);
    };
    if graph.dfa.has_empty() {
      graph.errors.extend(
        graph
          .leaves
          .iter()
          .enumerate()
          .filter(|&(_, leaf)| leaf.pattern.hir().properties().minimum_len() == Some(0))
          .map(|(leaf_id, _)| GraphError::EmptyMatch(LeafId(leaf_id))),
      );
      return Ok(graph);
    }

    graph.build_states(start_id)?;

    // Sort for generated code stability (by leaf id)
    // as the vec in the DisambiguationError is sorted by leaf id already
    graph.errors.sort_unstable();

    graph.mark_early_accepts();
    graph.remove_redundant_accepts();
    graph.prune_dead_ends();
    graph.deduplicate_states();

    Ok(graph)
  }

  /// Create one state per DFA state reachable from `start_id`, in ascending DFA state order, with
  /// its edges, the leaf it matches and the states that lead to it.
  #[allow(
    clippy::single_call_fn,
    reason = "translating the DFA into dense states is the step between compiling the DFA and optimizing the graph"
  )]
  fn build_states(&mut self, start_id: StateID) -> Result<(), String> {
    let dfa_lookup = get_states(&self.dfa, start_id)
      .enumerate()
      .map(|(idx, dfa_id)| (dfa_id, State(idx)))
      .collect::<BTreeMap<StateID, State>>();

    self.root = dfa_lookup
      .get(&start_id)
      .copied()
      .ok_or_else(|| String::from("Logos lost the start state while numbering the states of its DFA"))?;

    // For each state, construct its edges and determine which leaves it matches
    self.states = dfa_lookup
      .keys()
      .map(|&dfa_id| {
        let state_type = match Self::get_state_type(dfa_id, &self.leaves, &self.dfa) {
          Ok(state_type) => state_type,
          Err(ambiguous_leaves) => {
            self.errors.push(GraphError::Disambiguation(ambiguous_leaves));
            StateType::default()
          }
        };
        let normal = dfa_edges(&self.dfa, dfa_id)
          .into_iter()
          .filter_map(|(next_id, bytes)| dfa_lookup.get(&next_id).map(|&next_state| (bytes, next_state)))
          .collect();
        let eoi_id = self.dfa.next_eoi_state(dfa_id);
        // The dead state is not an end-of-input transition.
        let eoi = if eoi_id.as_usize() == 0 {
          None
        } else {
          dfa_lookup.get(&eoi_id).copied()
        };

        StateData {
          state_type,
          normal,
          eoi,
          backward: BTreeSet::new(),
        }
      })
      .collect();

    // Record each state as a parent of the states it leads to.
    let mut parents = vec![BTreeSet::new(); self.states.len()];
    for (child, parent) in self
      .states()
      .flat_map(|(parent, state_data)| state_data.iter_children().map(move |child| (child, parent)))
    {
      if let Some(child_parents) = parents.get_mut(child.0) {
        child_parents.extend([parent]);
      }
    }
    for (state_data, backward) in self.states.iter_mut().zip(parents) {
      state_data.backward = backward;
    }

    Ok(())
  }

  /// Mark the leaf of every state that cannot fail and whose children all accept the same leaf
  /// as an early match.
  #[allow(
    clippy::single_call_fn,
    reason = "early matches are decided first, because the redundant-accept pass relies on them"
  )]
  fn mark_early_accepts(&mut self) {
    let decisions = self
      .states()
      .filter_map(|(state, state_data)| {
        if state_data.can_error() {
          return None;
        }

        let mut child_accepts = state_data
          .iter_children()
          .filter_map(|child| self.get_state(child))
          .map(|child_data| child_data.state_type.accept)
          .collect::<BTreeSet<_>>()
          .into_iter();

        match (child_accepts.next(), child_accepts.next()) {
          (Some(Some(leaf_id)), None) => Some((state, leaf_id)),
          _ => None,
        }
      })
      .collect::<BTreeMap<_, _>>();

    for (state, state_data) in self.states_mut() {
      if let Some(&leaf_id) = decisions.get(&state) {
        state_data.state_type.early = Some(leaf_id);
      }
    }
  }

  /// Remove the late match of every state whose parents all matched the same leaf early.
  #[allow(
    clippy::single_call_fn,
    reason = "redundant late matches are removed after early matches are known and before dead ends are pruned"
  )]
  fn remove_redundant_accepts(&mut self) {
    let redundant = self
      .states()
      .filter_map(|(state, state_data)| {
        let leaf_id = state_data.state_type.accept?;
        state_data
          .backward
          .iter()
          .all(|&parent| {
            self
              .get_state(parent)
              .is_some_and(|parent_data| parent_data.state_type.early == Some(leaf_id))
          })
          .then_some(state)
      })
      .collect::<BTreeSet<_>>();

    for (state, state_data) in self.states_mut() {
      if redundant.contains(&state) {
        state_data.state_type.accept = None;
      }
    }
  }

  /// Remove every state from which no match can be reached, keeping the root.
  #[allow(
    clippy::single_call_fn,
    reason = "pruning needs the back edges, which it clears once the states that reach a match are known"
  )]
  fn prune_dead_ends(&mut self) {
    let mut visit_stack = self
      .states()
      .filter_map(|(state, state_data)| state_data.state_type.early_or_accept().map(|_| state))
      .collect::<Vec<_>>();

    // The root is retained even for a graph with no leaves.
    visit_stack.push(self.root);
    let mut reaches_accept = visit_stack.iter().copied().collect::<BTreeSet<_>>();

    while let Some(state) = visit_stack.pop() {
      let parents = self
        .get_state(state)
        .into_iter()
        .flat_map(|state_data| state_data.backward.iter().copied());
      visit_stack.extend(parents.filter(|&parent| reaches_accept.insert(parent)));
    }

    for state_data in &mut self.states {
      state_data.normal.retain(|&(_, target)| reaches_accept.contains(&target));
      state_data.eoi = state_data.eoi.filter(|target| reaches_accept.contains(target));
      state_data.backward.clear();
    }

    self.retain_states(&reaches_accept, true);
  }

  /// Merge states with identical data until no two states are identical.
  #[allow(
    clippy::single_call_fn,
    reason = "deduplication runs last because it relies on every other pass having normalized the state data"
  )]
  fn deduplicate_states(&mut self) {
    loop {
      let previous_len = self.states.len();

      // Each state is rewritten to the first state with identical data.
      let mut canonical = HashMap::new();
      let rewrites = self
        .states()
        .filter_map(|(state, state_data)| {
          let first = *canonical.entry(state_data).or_insert(state);
          (first != state).then_some((state, first))
        })
        .collect::<BTreeMap<_, _>>();

      self.rewrite_states(&rewrites);
      self.retain_states(&rewrites.keys().copied().collect(), false);

      if self.states.len() == previous_len {
        break;
      }
    }
  }

  /// Get the [`StateType`] of a DFA state: the highest-priority leaf it matches, or the leaves
  /// that match it at the same highest priority.
  #[allow(
    clippy::single_call_fn,
    reason = "the priority comparison that detects ambiguous leaves is separate from translating edges"
  )]
  fn get_state_type(state_id: StateID, leaves: &[Leaf], dfa: &OwnedDFA) -> Result<StateType, Vec<LeafId>> {
    // Get a list of all leaves that match in this state
    let matching_leaves = iter_matches(state_id, dfa)
      .filter_map(|leaf_id| leaves.get(leaf_id.0).map(|leaf| (leaf_id, leaf.priority)))
      .collect::<Vec<_>>();

    // Find the highest priority that matches at this state
    let Some(&(highest_leaf_id, highest_priority)) = matching_leaves.iter().max_by_key(|&&(_, priority)| priority) else {
      return Ok(StateType::default());
    };

    // Find all the leaves that match at said highest priority
    let matching_prio_leaves = matching_leaves
      .into_iter()
      .filter(|&(_, priority)| priority == highest_priority)
      .map(|(leaf_id, _)| leaf_id)
      .collect::<Vec<_>>();
    // Ensure that only one leaf matches at said highest priority
    if matching_prio_leaves.len() > 1 {
      return Err(matching_prio_leaves);
    }

    Ok(StateType {
      accept: Some(highest_leaf_id),
      early:  None,
    })
  }

  /// Retains only the states in `states` if `keep` is true, otherwise removes them.
  fn retain_states(&mut self, states: &BTreeSet<State>, keep: bool) {
    let rewrite_map = self
      .states()
      .map(|(state, _)| state)
      .filter(|state| states.contains(state) == keep)
      .enumerate()
      .map(|(new_idx, old_state)| (old_state, State(new_idx)))
      .collect::<BTreeMap<_, _>>();

    let mut old_states = (0_usize..).map(State);
    self
      .states
      .retain(|_| old_states.next().is_some_and(|old_state| states.contains(&old_state) == keep));

    self.rewrite_states(&rewrite_map);
  }

  /// Rewrites all edges in the graph. Any edge that went to a key state in `rewrites` is changed to
  /// point to the corresponding value state in `rewrites`.
  fn rewrite_states(&mut self, rewrites: &BTreeMap<State, State>) {
    for state_data in &mut self.states {
      state_data.rewrite_edges(rewrites);
    }

    self.root = remap_state(self.root, rewrites);
  }
}

/// Resolve a state through a rewrite map, retaining unmapped states unchanged.
fn remap_state(state: State, rewrites: &BTreeMap<State, State>) -> State {
  rewrites.get(&state).copied().unwrap_or(state)
}

impl fmt::Display for Graph {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let graph_rendered = self
      .states()
      .map(|(state, state_data)| {
        let transitions = format!("{state_data:#}");
        let indented = transitions
          .lines()
          .enumerate()
          .map(|(idx, line)| format!("{}{line}", if idx > 0 { "  " } else { "" }))
          .collect::<Vec<_>>()
          .join("\n");
        format!("  {state} => {indented}")
      })
      .collect::<Vec<_>>()
      .join("\n");

    f.write_str(&graph_rendered)
  }
}

#[cfg(test)]
mod tests {
  use std::collections::BTreeMap;
  use std::collections::BTreeSet;
  use std::collections::HashSet;
  use std::fmt;
  use std::ops::RangeInclusive;

  use proc_macro2::Span;
  use strict_test_support::ComparisonFailure;
  use strict_test_support::ensure_eq;

  use super::ByteClass;
  use super::Config;
  use super::Graph;
  use super::State;
  use super::StateData;
  use super::remap_state;
  use crate::derive::leaf::Leaf;
  use crate::derive::leaf::LeafId;
  use crate::derive::pattern::Pattern;
  use crate::derive::pattern::PatternKind;

  /// Result of comparing two values of the same type.
  type Compared<T> = Result<(), Box<ComparisonFailure<T, T>>>;

  /// Why a check on a compiled graph failed.
  #[derive(Debug, thiserror::Error)]
  enum GraphCheckFailure<T: fmt::Debug> {
    /// The test graph did not compile.
    #[error("the test graph did not compile: {0}")]
    Build(String),
    /// The graph differs from the expectation.
    #[error(transparent)]
    Compare(Box<ComparisonFailure<T, T>>),
  }

  /// Result of checking a compiled graph.
  type Checked<T> = Result<(), GraphCheckFailure<T>>;

  /// Compare `actual` with `expected` as the outcome of a graph check.
  fn ensure_graph<T: fmt::Debug + PartialEq>(actual: T, expected: T, context: &'static str) -> Checked<T> {
    ensure_eq(actual, expected, context)
      .map(drop)
      .map_err(|failure| GraphCheckFailure::Compare(Box::new(failure)))
  }

  /// Compile each `(source, priority)` regex into a leaf and build a graph from them.
  fn graph(sources: &[(&str, usize)], utf8_mode: bool) -> Result<Graph, String> {
    let leaves = sources
      .iter()
      .map(|&(source, priority)| {
        Pattern::compile(PatternKind::Regex, source, source.to_owned(), utf8_mode, false)
          .map(|pattern| Leaf::new(Span::call_site(), pattern).priority(priority))
      })
      .collect::<Result<Vec<_>, _>>()?;
    Graph::new(leaves, Config {
      utf8_mode,
    })
  }

  /// A byte class holding `bytes`, added in order.
  fn byte_class(bytes: impl IntoIterator<Item = u8>) -> ByteClass {
    let mut byte_class = ByteClass::new();
    for byte in bytes {
      byte_class.add_byte(byte);
    }
    byte_class
  }

  #[test]
  fn byte_class_extends_contiguous_ranges_and_separates_gaps() -> Compared<Vec<RangeInclusive<u8>>> {
    ensure_eq(
      byte_class([u8::MIN, 1, 3, u8::MAX]).ranges,
      vec![u8::MIN..=1, 3..=3, u8::MAX..=u8::MAX],
      "adjacent bytes share a range and separated bytes start new ones",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Comparisons as their ranges and excepted bytes.
  type ComparisonLayout = Vec<(RangeInclusive<u8>, Vec<u8>)>;

  #[test]
  fn comparisons_merge_one_byte_holes_and_preserve_larger_gaps() -> Compared<ComparisonLayout> {
    let comparisons = byte_class([1, 3, 6, 7]).impl_with_cmp();

    ensure_eq(
      comparisons.into_iter().map(|cmp| (cmp.range, cmp.except)).collect::<Vec<_>>(),
      vec![(1..=3, vec![2]), (6..=7, vec![])],
      "a one-byte hole becomes an exception and a wider gap starts a new comparison",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Normal edges and end-of-input edge of a rewritten state, and the end-of-input edge of a state
  /// whose target is not rewritten.
  type RewriteOutcome = (Vec<(ByteClass, State)>, Option<State>, Option<State>);

  #[test]
  fn edge_rewrites_map_known_targets_preserve_unknown_targets_and_merge_convergence() -> Compared<RewriteOutcome> {
    let mut state_data = StateData {
      normal: vec![
        (byte_class(*b"a"), State(1)),
        (byte_class(*b"b"), State(2)),
        (byte_class(*b"c"), State(3)),
      ],
      eoi: Some(State(4)),
      ..StateData::default()
    };
    let rewrites = BTreeMap::from([(State(1), State(7)), (State(2), State(7)), (State(4), State(8))]);
    state_data.rewrite_edges(&rewrites);

    let mut unmapped_eoi = StateData {
      eoi: Some(State(9)),
      ..StateData::default()
    };
    unmapped_eoi.rewrite_edges(&rewrites);

    ensure_eq(
      (state_data.normal, state_data.eoi, unmapped_eoi.eoi),
      (
        vec![(byte_class(*b"c"), State(3)), (byte_class(*b"ab"), State(7))],
        Some(State(8)),
        Some(State(9)),
      ),
      "edges to one rewritten target merge, unmapped targets stay, and the end-of-input edge is rewritten too",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn state_remapping_has_mapped_and_identity_polarities() -> Compared<[State; 2]> {
    let rewrites = BTreeMap::from([(State(1), State(2))]);

    ensure_eq(
      [remap_state(State(1), &rewrites), remap_state(State(3), &rewrites)],
      [State(2), State(3)],
      "a mapped state is replaced and an unmapped one is kept",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn state_data_alternate_format_includes_edges_while_plain_format_omits_them() -> Compared<[String; 2]> {
    let state_data = StateData {
      normal: vec![(byte_class(*b"a"), State(1))],
      eoi: Some(State(2)),
      ..StateData::default()
    };

    ensure_eq(
      [format!("{state_data}"), format!("{state_data:#}")],
      [
        "StateData()".to_owned(),
        "StateData() {\n  a => state1\n  EOI => state2\n}".to_owned(),
      ],
      "only the alternate format lists the edges",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Whether the root can fail, the early leaf of the root, the early leaf of each root target,
  /// and whether any state keeps a late match.
  type MatchLayout = (bool, Option<LeafId>, Vec<Option<LeafId>>, bool);

  /// What `graph` decided about early and late matches around its root, or `None` without a
  /// root state.
  fn match_layout(graph: &Graph) -> Option<MatchLayout> {
    let root = graph.get_state(graph.root())?;
    Some((
      root.can_error(),
      root.state_type.early,
      root
        .normal
        .iter()
        .map(|&(_, target)| graph.get_state(target).and_then(|target_data| target_data.state_type.early))
        .collect(),
      graph.states().any(|(_, state_data)| state_data.state_type.accept.is_some()),
    ))
  }

  #[test]
  fn total_byte_pattern_marks_early_and_removes_redundant_late_accept() -> Checked<Option<MatchLayout>> {
    let graph = graph(&[("(?s:.)", 1)], false).map_err(GraphCheckFailure::Build)?;

    ensure_graph(
      match_layout(&graph),
      Some((false, None, vec![Some(LeafId(0))], false)),
      "every byte leads from the root to one early match and no late match remains",
    )
  }

  #[test]
  fn plain_literal_keeps_root_fallible_and_eliminates_redundant_late_accept() -> Checked<Option<MatchLayout>> {
    let graph = graph(&[("a", 2)], true).map_err(GraphCheckFailure::Build)?;

    ensure_graph(
      match_layout(&graph),
      Some((true, None, vec![Some(LeafId(0))], false)),
      "the root fails on other bytes, the state after the literal matches early, and no late match remains",
    )
  }

  /// The number of states, whether the root and every edge are in range, whether all back edges
  /// were cleared, the number of states reachable from the root, and the number of distinct states.
  type InvariantLayout = (usize, bool, bool, usize, usize);

  #[test]
  fn optimized_graph_preserves_dense_reachable_unique_state_invariants() -> Checked<InvariantLayout> {
    let graph = graph(&[("ab", 4), ("a+", 3), ("[0-9]+", 2), ("_", 1)], true).map_err(GraphCheckFailure::Build)?;
    let state_count = graph.states().len();

    let mut reachable = BTreeSet::from([graph.root()]);
    let mut visit_stack = vec![graph.root()];
    while let Some(state) = visit_stack.pop() {
      let Some(state_data) = graph.get_state(state) else {
        continue;
      };
      visit_stack.extend(state_data.iter_children().filter(|&child| reachable.insert(child)));
    }

    ensure_graph(
      (
        state_count,
        graph.root().index() < state_count
          && graph
            .states()
            .all(|(_, state_data)| state_data.iter_children().all(|target| target.index() < state_count)),
        graph.states().all(|(_, state_data)| state_data.backward.is_empty()),
        reachable.len(),
        graph.states().map(|(_, state_data)| state_data).collect::<HashSet<_>>().len(),
      ),
      (state_count, true, true, state_count, state_count),
      "states are dense, reachable from the root, free of back edges and distinct",
    )
  }
}
