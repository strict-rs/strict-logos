use std::ascii::escape_default;
use std::collections::HashMap;
use std::collections::HashSet;
use std::collections::hash_map::Entry;
use std::fmt;
use std::ops::RangeInclusive;

use dfa_util::OwnedDFA;
use dfa_util::get_states;
use dfa_util::iter_matches;
use regex_automata::Anchored;
use regex_automata::MatchKind;
use regex_automata::dfa::Automaton;
use regex_automata::dfa::StartKind;
use regex_automata::dfa::dense::DFA;
use regex_automata::nfa::thompson::NFA;
use regex_automata::util::primitives::StateID;

use crate::leaf::Leaf;
use crate::leaf::LeafId;

mod dfa_util;
#[cfg(any(feature = "debug", test))]
mod export;

/// A configuration used to construct a graph
#[derive(Debug)]
pub struct Config {
  /// When true, the graph should only allow matching valid UTF-8 sequences of bytes.
  pub utf8_mode: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GraphError {
  /// Error when the DFA is missing a universal start state
  NoUniversalStart,

  /// Error when a leaf can match the empty string
  EmptyMatch(LeafId),

  /// Disambiguation error when a DFA state matches
  /// two (or more) leaves with the same priority
  Disambiguation(Vec<LeafId>),
}

/// This type holds information about a given [State]. Namely, whether
/// it is a match state for a leaf or not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StateType {
  // If non-None, this state matches this leaf, and the match extends from the start offset
  // up to (but not including) the most recently read byte.
  pub accept: Option<LeafId>,
  // If non-None, this state matches this leaf, and the match extends from the start offset
  // through the most recently read byte.
  pub early:  Option<LeafId>,
}

impl StateType {
  /// Collapse the `early` and `accept` fields into a single field, if either is set. (Priority
  /// is given to `early`.)
  fn early_or_accept(&self) -> Option<LeafId> {
    self.early.or(self.accept)
  }
}

/// This type uniquely identifies the state of the Logos state machine.
/// It is an index into the `states` field of the [Graph] struct.
#[derive(Copy, Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct State(usize);

impl fmt::Display for State {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "state{}", self.0)
  }
}

impl State {
  pub(crate) fn index(self) -> usize {
    self.0
  }

  pub fn pascal_case(&self) -> String {
    format!("State{}", self.0)
  }

  pub fn snake_case(&self) -> String {
    format!("{self}")
  }
}

/// This struct includes all information attached to a [State] without duplicating its dense index
/// in the owning [Graph].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct StateData {
  /// The type of the [State] object this struct defines
  pub state_type: StateType,
  /// The "normal" transitions (those that consume a byte of input) from this state to another
  /// state
  pub normal:     Vec<(ByteClass, State)>,
  /// The "eoi" transition (the transition taken if this state immediately precedes the end of
  /// the input), if any.
  pub eoi:        Option<State>,
  /// States that can transition to this state
  /// TODO: list when valid
  pub backward:   Vec<State>,
}

impl StateData {
  /// Create a new [StateData] object with the given [StateID]
  ///
  /// This is used when constructing the context free graph, where each DFA [StateID] corresponds
  /// uniquely to a [State].
  fn new() -> Self {
    Default::default()
  }

  /// An iterator over all [State] objects directly reachable from this state
  fn iter_children<'a>(&'a self) -> impl Iterator<Item = State> + 'a {
    self.normal.iter().map(|(_bc, s)| *s).chain(self.eoi.iter().cloned())
  }

  /// Add a backreference to the given state, which specifies that `self` is reachable from
  /// `state`.
  fn add_back_edge(&mut self, state: State) {
    if let Err(index) = self.backward.binary_search(&state) {
      self.backward.insert(index, state);
    }
  }

  /// Using this function to initialize the edges from a hashmap will
  /// sort the resulting vec by state number for generated code stability
  fn set_normal_edges(&mut self, edges: HashMap<State, ByteClass>) {
    self.normal = edges.into_iter().map(|(s, bc)| (bc, s)).collect();
    self.normal.sort_unstable_by_key(|(_bc, s)| *s);
  }

  /// Rewrite every outgoing edge through the canonical state map.
  fn rewrite_edges(&mut self, rewrites: &HashMap<State, State>) {
    let mut rewritten = HashMap::<State, ByteClass>::new();

    for (byte_class, target) in std::mem::take(&mut self.normal) {
      match rewritten.entry(remap_state(target, rewrites)) {
        Entry::Occupied(mut entry) => entry.get_mut().merge(&byte_class),
        Entry::Vacant(entry) => {
          entry.insert(byte_class);
        }
      }
    }

    self.set_normal_edges(rewritten);
    self.eoi = self.eoi.map(|target| remap_state(target, rewrites));
  }

  // Determine if there is a byte that doesn't have a next state (is an error) for this state.
  fn can_error(&self) -> bool {
    let mut covered_ranges = self
      .normal
      .iter()
      .flat_map(|(bc, _s)| bc.ranges.iter().cloned())
      .collect::<Vec<_>>();
    covered_ranges.sort_unstable_by_key(|r| *r.start());

    if !covered_ranges.first().map(|bc| *bc.start() == 0).unwrap_or(false) {
      return true;
    }
    if !covered_ranges.last().map(|bc| *bc.end() == 255).unwrap_or(false) {
      return true;
    }

    for pair in covered_ranges.windows(2) {
      let first = &pair[0];
      let second = &pair[1];
      if *first.end() + 1 < *second.start() {
        return true;
      }
    }

    false
  }
}

impl fmt::Display for StateData {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "StateData(")?;
    if let Some(leaf_id) = self.state_type.accept {
      write!(f, "accept({}) ", leaf_id.0)?
    }
    if let Some(leaf_id) = self.state_type.early {
      write!(f, "early({}) ", leaf_id.0)?
    }
    write!(f, ")")?;
    if f.alternate() {
      writeln!(f, " {{")?;
      for (bc, state) in &self.normal {
        writeln!(f, "  {bc} => {state}")?;
      }
      if let Some(eoi_state) = &self.eoi {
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
pub struct ByteClass {
  pub ranges: Vec<RangeInclusive<u8>>,
}

impl ByteClass {
  /// Create a new empty [ByteClass] that doesn't match any bytes.
  fn new() -> Self {
    ByteClass {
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

  pub fn to_table(&self) -> [bool; 256] {
    let mut table_bits = [false; 256];
    for range in self.ranges.iter() {
      for byte in range.clone() {
        table_bits[byte as usize] = true;
      }
    }

    table_bits
  }

  pub fn merge(&mut self, other: &ByteClass) {
    // TODO: this could be more efficient
    let my_table = self.to_table();
    let other_table = other.to_table();
    self.ranges.clear();
    for (byte, (mine, theirs)) in my_table.into_iter().zip(other_table).enumerate() {
      if mine || theirs {
        self.add_byte(byte as u8);
      }
    }
  }

  /// Implement this [ByteClass] using a list of [Comparisons].
  pub fn impl_with_cmp(&self) -> Vec<Comparisons> {
    let mut ranges: Vec<Comparisons> = Vec::new();
    for next_range in &self.ranges {
      if let Some(comparisons) = ranges.last_mut()
        && comparisons.try_extend_one_byte_gap(next_range)
      {
        continue;
      }

      ranges.push(Comparisons::new(next_range.clone()));
    }

    ranges
  }
}

impl fmt::Display for ByteClass {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (idx, range) in self.ranges.iter().enumerate() {
      if range.start() == range.end() {
        write!(f, "{}", escape_default(*range.start()))?;
      } else {
        write!(f, "{}..={}", escape_default(*range.start()), escape_default(*range.end()))?;
      }

      if idx < self.ranges.len() - 1 {
        if f.alternate() {
          writeln!(f)?;
        } else {
          write!(f, "|")?;
        }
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
pub struct Comparisons {
  pub range:  RangeInclusive<u8>,
  pub except: Vec<u8>,
}

impl Comparisons {
  pub fn new(range: RangeInclusive<u8>) -> Self {
    Comparisons {
      range,
      except: Vec::new(),
    }
  }

  /// Extend this comparison across exactly one omitted byte.
  fn try_extend_one_byte_gap(&mut self, next_range: &RangeInclusive<u8>) -> bool {
    let Some(expected_start) = self.range.end().checked_add(2) else {
      return false;
    };

    if expected_start != *next_range.start() {
      return false;
    }

    let start = *self.range.start();
    self.range = start..=*next_range.end();
    self.except.push(expected_start - 1);

    true
  }

  pub fn count_ops(&self) -> usize {
    (if *self.range.start() == *self.range.end() {
      // Implement with a single == operation
      1
    } else {
      let mut edges = 0;
      // Only have to check limits that aren't enforced by the type itself
      if *self.range.start() > u8::MIN {
        edges += 1
      }
      if *self.range.end() < u8::MAX {
        edges += 1
      }
      edges
    }) + self.except.len() // One extra != operation for each exception
  }
}

/// This struct represents a complete state machine graph. The semantic are as follows.
///
/// Execution starts in the state indicated by the `root` field. To transition to a new state, the
/// executor reads a byte from the input, and then proceeds to a new state according to the current
/// states transitions (taking the EOI transition if there are no more bytes to read). Whenever the
/// executor reaches a state of the type [StateType::Accept], it should save the current offset - 1
/// into the input. When the executor reads an input byte (or EOI) that has no corresponding
/// transition, it should return a match on the leaf indicated by its context, using the span of
/// the input from where it began the match state to the saved offset.
#[derive(Debug)]
pub struct Graph {
  /// The leaves used to construct the graph
  leaves: Vec<Leaf>,
  /// The dfa used to construct the graph
  dfa:    OwnedDFA,
  /// The states (and edges, within [StateData]), that make up the graph
  states: Vec<StateData>,
  /// The initial state (root) of the graph
  root:   State,
  /// Any disambiguation errors encountered when constructing the graph
  errors: Vec<GraphError>,
}

impl Graph {
  /// Get the root (initial) state of the graph
  pub fn root(&self) -> State {
    self.root
  }

  /// Iterate over every state and its data in dense index order.
  pub fn states(&self) -> impl ExactSizeIterator<Item = (State, &StateData)> + DoubleEndedIterator + '_ {
    self.states.iter().enumerate().map(|(index, data)| (State(index), data))
  }

  /// Mutably iterate over every state and its data in dense index order.
  fn states_mut(&mut self) -> impl ExactSizeIterator<Item = (State, &mut StateData)> + DoubleEndedIterator + '_ {
    self.states.iter_mut().enumerate().map(|(index, data)| (State(index), data))
  }

  /// Get a reference to the [StateData] corresponding to a state
  pub fn get_state(&self, state: State) -> &StateData {
    &self.states[state.0]
  }

  /// Get a reference to the leaf corresponding to a leaf identifier.
  pub fn get_leaf(&self, leaf: LeafId) -> &Leaf {
    &self.leaves[leaf.0]
  }

  /// Get a reference to the leaves used to generate this graph
  pub fn leaves(&self) -> &[Leaf] {
    &self.leaves
  }

  /// Get a reference to the DFA used to generate this graph
  pub fn dfa(&self) -> &OwnedDFA {
    &self.dfa
  }

  /// Iterate over all the disambiguation errors encountered while generating this graph
  pub fn errors<'b>(&'b self) -> impl Iterator<Item = &'b GraphError> + 'b {
    self.errors.iter()
  }

  /// Construct a context-free graph from a set of [Leaf] objects and a [Config]. Context-free
  /// means that the most recently matched leaf is not inherent to the current state, and must be
  /// tracked separately by the matching engine. This is simpler because it means that the
  /// graph's states correspond 1:1 with the DFA's states, but it means you can't statically
  /// dispatch the leaf handlers.
  pub fn new(leaves: Vec<Leaf>, config: Config) -> Result<Self, String> {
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

    let mut graph = Graph {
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
      for (leaf_id, leaf) in graph.leaves.iter().enumerate() {
        if leaf.pattern.hir().properties().minimum_len() == Some(0) {
          graph.errors.push(GraphError::EmptyMatch(LeafId(leaf_id)));
        }
      }
      return Ok(graph);
    }

    // First, get a list of all states, and map the DFA StateIDs to ascending indexes
    let dfa_lookup = get_states(&graph.dfa, start_id)
      .enumerate()
      .map(|(idx, dfa_id)| (dfa_id, State(idx)))
      .collect::<HashMap<StateID, State>>();

    graph.root = dfa_lookup[&start_id];
    graph.states = vec![StateData::new(); dfa_lookup.len()];

    // Now, for each state, construct its edges and determine which leaves it matches
    for (dfa_id, state_id) in dfa_lookup.iter() {
      let dfa_id = *dfa_id;

      let state_data = &mut graph.states[state_id.0];
      match Self::get_state_type(dfa_id, &graph.leaves, &graph.dfa) {
        Ok(state_type) => state_data.state_type = state_type,
        Err(ambiguous_leaves) => graph.errors.push(GraphError::Disambiguation(ambiguous_leaves)),
      }
      let mut result: HashMap<State, ByteClass> = HashMap::new();
      for input_byte in u8::MIN..=u8::MAX {
        let next_id = graph.dfa.next_state(dfa_id, input_byte);

        // Don't need to account for the dead state
        if next_id.as_usize() == 0 {
          continue;
        }

        let next_state = dfa_lookup[&next_id];

        result.entry(next_state).or_insert(ByteClass::new()).add_byte(input_byte);
      }

      state_data.set_normal_edges(result);

      let eoi_id = graph.dfa.next_eoi_state(dfa_id);
      state_data.eoi = if eoi_id.as_usize() == 0 {
        None
      } else {
        Some(dfa_lookup[&eoi_id])
      };

      for child in state_data.iter_children().collect::<Vec<_>>() {
        graph.states[child.0].add_back_edge(*state_id);
      }
    }

    // Sort for generated code stability (by leaf id)
    // as the vec in the DisambiguationError is sorted by leaf id already
    graph.errors.sort_unstable();

    graph.mark_early_accepts();
    graph.remove_redundant_accepts();
    graph.prune_dead_ends();
    graph.deduplicate_states();

    Ok(graph)
  }

  fn mark_early_accepts(&mut self) {
    let decisions = self
      .states()
      .filter_map(|(state, state_data)| {
        if state_data.can_error() {
          return None;
        }

        let mut child_accepts = state_data
          .iter_children()
          .map(|child| self.get_state(child).state_type.accept)
          .collect::<HashSet<_>>()
          .into_iter();

        match (child_accepts.next(), child_accepts.next()) {
          (Some(Some(leaf_id)), None) => Some((state, leaf_id)),
          _ => None,
        }
      })
      .collect::<Vec<_>>();

    for (state, state_data) in self.states_mut() {
      if let Ok(decision) = decisions.binary_search_by_key(&state, |(state, _leaf)| *state) {
        state_data.state_type.early = Some(decisions[decision].1);
      }
    }
  }

  fn remove_redundant_accepts(&mut self) {
    let redundant = self
      .states()
      .filter_map(|(state, state_data)| {
        let leaf_id = state_data.state_type.accept?;
        state_data
          .backward
          .iter()
          .all(|&parent| self.get_state(parent).state_type.early == Some(leaf_id))
          .then_some(state)
      })
      .collect::<Vec<_>>();

    for (state, state_data) in self.states_mut() {
      if redundant.binary_search(&state).is_ok() {
        state_data.state_type.accept = None;
      }
    }
  }

  fn prune_dead_ends(&mut self) {
    let mut visit_stack = self
      .states()
      .filter_map(|(state, data)| data.state_type.early_or_accept().map(|_| state))
      .collect::<Vec<_>>();

    // The root is retained even for a graph with no leaves.
    visit_stack.push(self.root);
    let mut reaches_accept = visit_stack.iter().copied().collect::<HashSet<_>>();

    while let Some(state) = visit_stack.pop() {
      for &parent in &self.get_state(state).backward {
        if reaches_accept.insert(parent) {
          visit_stack.push(parent);
        }
      }
    }

    for (_state, state_data) in self.states_mut() {
      state_data.normal.retain(|(_bytes, target)| reaches_accept.contains(target));
      state_data.eoi = state_data.eoi.filter(|target| reaches_accept.contains(target));
      state_data.backward.clear();
    }

    self.retain_states(&reaches_accept, true);
  }

  fn deduplicate_states(&mut self) {
    loop {
      let previous_len = self.states.len();
      let rewrites = {
        let mut canonical = HashMap::new();
        let mut rewrites = HashMap::new();

        for (state, state_data) in self.states() {
          match canonical.entry(state_data) {
            Entry::Vacant(entry) => {
              entry.insert(state);
            }
            Entry::Occupied(entry) => {
              rewrites.insert(state, *entry.get());
            }
          }
        }

        rewrites
      };

      self.rewrite_states(&rewrites);
      self.retain_states(&rewrites.keys().copied().collect(), false);

      if self.states.len() == previous_len {
        break;
      }
    }
  }

  /// Get the [StateType] of a [State] from the cache, or calculate it if it isn't present in the
  /// cache.
  fn get_state_type(state_id: StateID, leaves: &[Leaf], dfa: &OwnedDFA) -> Result<StateType, Vec<LeafId>> {
    // Get a list of all leaves that match in this state
    let matching_leaves = iter_matches(state_id, dfa)
      .map(|leaf_id| (leaf_id, leaves[leaf_id.0].priority))
      .collect::<Vec<_>>();

    // Find the highest priority that matches at this state
    if let Some(&(highest_leaf_id, highest_priority)) = matching_leaves.iter().max_by_key(|(_leaf_id, priority)| priority) {
      // Find all the leaves that match at said highest priority
      let matching_prio_leaves: Vec<LeafId> = matching_leaves
        .into_iter()
        .filter(|(_leaf_id, priority)| *priority == highest_priority)
        .map(|(leaf_id, _priority)| leaf_id)
        .collect();
      // Ensure that only one leaf matches at said highest priority
      if matching_prio_leaves.len() > 1 {
        return Err(matching_prio_leaves);
      }

      Ok(StateType {
        accept: Some(highest_leaf_id),
        early:  None,
      })
    } else {
      Ok(StateType::default())
    }
  }

  /// Retains only the states in `states` if `keep` is true, otherwise removes them.
  fn retain_states(&mut self, states: &HashSet<State>, keep: bool) {
    let rewrite_map: HashMap<State, State> = self
      .states()
      .map(|(state, _data)| state)
      .filter(|state| states.contains(state) == keep)
      .enumerate()
      .map(|(new_idx, old_state)| (old_state, State(new_idx)))
      .collect();

    let mut index = 0;
    self.states.retain(|_state_data| {
      let retain = states.contains(&State(index)) == keep;
      index += 1;
      retain
    });

    self.rewrite_states(&rewrite_map);
  }

  /// Rewrites all edges in the graph. Any edge that went to a key state in `rewrites` is changed to
  /// point to the corresponding value state in `rewrites`.
  fn rewrite_states(&mut self, rewrites: &HashMap<State, State>) {
    for (_state, state_data) in self.states_mut() {
      state_data.rewrite_edges(rewrites);
    }

    self.root = remap_state(self.root, rewrites);
  }
}

/// Resolve a state through a rewrite map, retaining unmapped states unchanged.
fn remap_state(state: State, rewrites: &HashMap<State, State>) -> State {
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
  use proc_macro2::Span;

  use super::*;
  use crate::pattern::Pattern;

  fn leaf(source: &str, unicode: bool, priority: usize) -> Leaf {
    let pattern = Pattern::compile(false, source, source.to_owned(), unicode, false).expect("test pattern should compile");
    Leaf::new(Span::call_site(), pattern).priority(priority)
  }

  fn byte_class(bytes: impl IntoIterator<Item = u8>) -> ByteClass {
    let mut byte_class = ByteClass::new();
    for byte in bytes {
      byte_class.add_byte(byte);
    }
    byte_class
  }

  #[test]
  fn byte_class_extends_contiguous_ranges_and_separates_gaps() {
    let bytes = byte_class([u8::MIN, 1, 3, u8::MAX]);

    assert_eq!(bytes.ranges, vec![u8::MIN..=1, 3..=3, u8::MAX..=u8::MAX]);
  }

  #[test]
  fn comparisons_merge_one_byte_holes_and_preserve_larger_gaps() {
    let comparisons = byte_class([1, 3, 6, 7]).impl_with_cmp();

    assert_eq!(comparisons.len(), 2);
    assert_eq!(comparisons[0].range, 1..=3);
    assert_eq!(comparisons[0].except, vec![2]);
    assert_eq!(comparisons[1].range, 6..=7);
    assert!(comparisons[1].except.is_empty());
  }

  #[test]
  fn edge_rewrites_map_known_targets_preserve_unknown_targets_and_merge_convergence() {
    let mut state_data = StateData {
      normal: vec![
        (byte_class(*b"a"), State(1)),
        (byte_class(*b"b"), State(2)),
        (byte_class(*b"c"), State(3)),
      ],
      eoi: Some(State(4)),
      ..StateData::default()
    };
    let rewrites = HashMap::from([(State(1), State(7)), (State(2), State(7)), (State(4), State(8))]);

    state_data.rewrite_edges(&rewrites);

    assert_eq!(state_data.normal.len(), 2);
    assert_eq!(state_data.normal[0], (byte_class(*b"c"), State(3)));
    assert_eq!(state_data.normal[1], (byte_class(*b"ab"), State(7)));
    assert_eq!(state_data.eoi, Some(State(8)));

    let mut unmapped_eoi = StateData {
      eoi: Some(State(9)),
      ..StateData::default()
    };
    unmapped_eoi.rewrite_edges(&rewrites);
    assert_eq!(unmapped_eoi.eoi, Some(State(9)));
  }

  #[test]
  fn state_remapping_has_mapped_and_identity_polarities() {
    let rewrites = HashMap::from([(State(1), State(2))]);

    assert_eq!(remap_state(State(1), &rewrites), State(2));
    assert_eq!(remap_state(State(3), &rewrites), State(3));
  }

  #[test]
  fn state_data_alternate_format_includes_edges_while_plain_format_omits_them() {
    let state_data = StateData {
      normal: vec![(byte_class(*b"a"), State(1))],
      eoi: Some(State(2)),
      ..StateData::default()
    };

    assert_eq!(format!("{state_data}"), "StateData()");

    let alternate = format!("{state_data:#}");
    assert!(alternate.contains("a => state1"));
    assert!(alternate.contains("EOI => state2"));
  }

  #[test]
  fn total_byte_pattern_marks_early_and_removes_redundant_late_accept() {
    let graph = Graph::new(vec![leaf("(?s:.)", false, 1)], Config {
      utf8_mode: false
    })
    .expect("test graph should compile");

    let root = graph.get_state(graph.root());
    assert!(!root.can_error());
    let [(_bytes, target)] = root.normal.as_slice() else {
      panic!("total byte pattern should have one root transition");
    };
    assert_eq!(graph.get_state(*target).state_type.early, Some(LeafId(0)));
    assert!(graph.states().all(|(_state, data)| data.state_type.accept.is_none()));
  }

  #[test]
  fn plain_literal_keeps_root_fallible_and_eliminates_redundant_late_accept() {
    let graph = Graph::new(vec![leaf("a", true, 2)], Config {
      utf8_mode: true
    })
    .expect("test graph should compile");

    let root = graph.get_state(graph.root());
    assert!(root.can_error());
    assert_eq!(root.state_type.early, None);
    assert!(graph.states().any(|(_state, data)| data.state_type.early == Some(LeafId(0))));
    assert!(graph.states().all(|(_state, data)| data.state_type.accept.is_none()));
  }

  #[test]
  fn optimized_graph_preserves_dense_reachable_unique_state_invariants() {
    let graph = Graph::new(
      vec![
        leaf("ab", true, 4),
        leaf("a+", true, 3),
        leaf("[0-9]+", true, 2),
        leaf("_", true, 1),
      ],
      Config {
        utf8_mode: true
      },
    )
    .expect("test graph should compile");

    let state_count = graph.states().len();
    assert!(graph.root().index() < state_count);

    for (_state, data) in graph.states() {
      assert!(data.iter_children().all(|target| target.index() < state_count));
      assert!(data.backward.is_empty());
    }

    let mut reachable = HashSet::from([graph.root()]);
    let mut visit_stack = vec![graph.root()];
    while let Some(state) = visit_stack.pop() {
      for child in graph.get_state(state).iter_children() {
        if reachable.insert(child) {
          visit_stack.push(child);
        }
      }
    }
    assert_eq!(reachable.len(), state_count);

    let unique = graph.states().map(|(_state, data)| data).collect::<HashSet<_>>();
    assert_eq!(unique.len(), state_count);
  }
}
