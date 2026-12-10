//! Rendering of the graph as Graphviz DOT and Mermaid diagrams.

use core::fmt;
use core::fmt::Write as _;
#[cfg(feature = "debug")]
use std::ffi::OsStr;
#[cfg(feature = "debug")]
use std::fs;
#[cfg(feature = "debug")]
use std::io;
#[cfg(feature = "debug")]
use std::path::Path;
#[cfg(feature = "debug")]
use std::path::PathBuf;

use crate::derive::graph::Graph;
use crate::derive::graph::State;
use crate::derive::graph::StateType;

/// Border color of a node.
#[derive(Clone, Copy)]
enum NodeColor {
  /// A state that matches no leaf, or an edge.
  Black,
  /// A state that matches a leaf.
  Green,
}

impl NodeColor {
  /// The color as a Graphviz color name.
  const fn fmt_dot(self) -> &'static str {
    match self {
      Self::Black => "black",
      Self::Green => "green",
    }
  }

  /// The color as a Mermaid stroke color.
  const fn fmt_mmd(self) -> &'static str {
    match self {
      Self::Black => "#000000",
      Self::Green => "#00C853",
    }
  }
}

/// Shape of a node.
#[derive(Clone, Copy)]
enum NodeShape {
  /// A state.
  Rectangle,
  /// An edge between states.
  Rhombus,
}

/// A diagram language the graph can be written in.
trait ExportFormat {
  /// Write the lines that open the diagram.
  fn write_header(out: &mut String) -> fmt::Result;

  /// Write the lines that close the diagram.
  fn write_footer(out: &mut String) -> fmt::Result;

  /// Write one node.
  fn write_node(out: &mut String, id: &str, label: &str, color: NodeColor, shape: NodeShape) -> fmt::Result;

  /// Write one link between nodes.
  fn write_link(out: &mut String, from: &str, to: &str) -> fmt::Result;

  /// Escape `label` for use inside a quoted label.
  fn escape(label: &str) -> String;
}

/// The Graphviz DOT language.
struct Dot;

impl ExportFormat for Dot {
  fn write_header(out: &mut String) -> fmt::Result {
    writeln!(out, "digraph {{")?;
    writeln!(out, "node[shape=box];")?;
    writeln!(out, "splines=ortho;")
  }

  fn write_footer(out: &mut String) -> fmt::Result {
    writeln!(out, "}}")
  }

  fn write_node(out: &mut String, id: &str, label: &str, color: NodeColor, shape: NodeShape) -> fmt::Result {
    let shape_str = match shape {
      NodeShape::Rectangle => "box",
      NodeShape::Rhombus => "diamond",
    };
    writeln!(out, "{id}[label=\"{label}\",color={},shape={shape_str}];", color.fmt_dot())
  }

  fn write_link(out: &mut String, from: &str, to: &str) -> fmt::Result {
    writeln!(out, "{from}->{to};")
  }

  fn escape(label: &str) -> String {
    label.escape_default().to_string()
  }
}

/// The Mermaid flowchart language.
struct Mermaid;

impl ExportFormat for Mermaid {
  fn write_header(out: &mut String) -> fmt::Result {
    writeln!(out, "flowchart TB")
  }

  fn write_footer(_out: &mut String) -> fmt::Result {
    Ok(())
  }

  fn write_node(out: &mut String, id: &str, label: &str, color: NodeColor, shape: NodeShape) -> fmt::Result {
    match shape {
      NodeShape::Rectangle => writeln!(out, "{id}[\"{label}\"]")?,
      NodeShape::Rhombus => writeln!(out, "{id}{{\"{label}\"}}")?,
    }
    writeln!(out, "style {id} stroke:{}", color.fmt_mmd())
  }

  fn write_link(out: &mut String, from: &str, to: &str) -> fmt::Result {
    writeln!(out, "{from}-->{to}")
  }

  fn escape(label: &str) -> String {
    let mut result = String::new();
    for character in label.chars() {
      match character {
        '"' => result.push_str("&quot"),
        '\\' => result.push_str("\\\\"),
        '\n' => result.push_str("<br>"),
        _ => result.push(character),
      }
    }

    result
  }
}

/// Why the diagrams of a graph could not be written.
#[cfg(feature = "debug")]
#[derive(Debug, thiserror::Error)]
pub(super) enum ExportError {
  /// The export path names a file that is neither a DOT nor a Mermaid diagram.
  #[error("Export path must end in '.dot' or '.mmd', or it must be a directory.")]
  Extension,
  /// The directory of a diagram could not be created.
  #[error("failed to create {}: {source}", path.display())]
  CreateDir {
    /// The directory.
    path:   PathBuf,
    /// Why it could not be created.
    source: io::Error,
  },
  /// A diagram could not be written.
  #[error("failed to write {}: {source}", path.display())]
  Write {
    /// The diagram file.
    path:   PathBuf,
    /// Why it could not be written.
    source: io::Error,
  },
  /// A diagram could not be rendered.
  #[error(transparent)]
  Render(#[from] fmt::Error),
}

/// Write the diagrams of `graph` to `path_str`: a `.dot` or `.mmd` file, or a directory that
/// receives `name.dot` and `name.mmd`.
#[cfg(feature = "debug")]
#[allow(
  clippy::single_call_fn,
  reason = "the `export_dir` option writes its diagrams in this one step of `generate`, which only the debug feature compiles"
)]
pub(super) fn generate_graphs(path_str: &str, name: &str, graph: &Graph) -> Result<(), ExportError> {
  let path = Path::new(path_str);

  let (dot_path, mmd_path) = match path.extension().map(OsStr::to_str) {
    Some(Some("dot")) => (Some(path.to_owned()), None),
    Some(Some("mmd")) => (None, Some(path.to_owned())),
    Some(_) => return Err(ExportError::Extension),
    None => (Some(path.join(format!("{name}.dot"))), Some(path.join(format!("{name}.mmd")))),
  };

  if let Some(dot_file) = dot_path {
    write_diagram(&dot_file, &export_graph::<Dot>(graph)?)?;
  }
  if let Some(mmd_file) = mmd_path {
    write_diagram(&mmd_file, &export_graph::<Mermaid>(graph)?)?;
  }

  Ok(())
}

/// Write `diagram` to `path`, creating its directory first.
#[cfg(feature = "debug")]
fn write_diagram(path: &Path, diagram: &str) -> Result<(), ExportError> {
  if let Some(parent) = path.parent() {
    fs::create_dir_all(parent).map_err(|source| ExportError::CreateDir {
      path: parent.to_owned(),
      source,
    })?;
  }

  fs::write(path, diagram).map_err(|source| ExportError::Write {
    path: path.to_owned(),
    source,
  })
}

/// Identifier of the node for `state`.
fn node_id(state: State) -> String {
  format!("n{}", state.index())
}

/// The graph in the diagram language `Fmt`.
fn export_graph<Fmt: ExportFormat>(graph: &Graph) -> Result<String, fmt::Error> {
  let mut out = String::new();

  Fmt::write_header(&mut out)?;

  for (state, state_data) in graph.states() {
    let id = node_id(state);
    let state_id = state.index();
    let label = Fmt::escape(&match state_data.state_type {
      StateType {
        early: Some(leaf_id), ..
      } => format!("State {state_id}\nearly({})", leaf_id.0),
      StateType {
        accept: Some(leaf_id), ..
      } => format!("State {state_id}\nlate({})", leaf_id.0),
      StateType {
        ..
      } => format!("State {state_id}"),
    });
    let color = if state_data.state_type.early_or_accept().is_some() {
      NodeColor::Green
    } else {
      NodeColor::Black
    };

    Fmt::write_node(&mut out, &id, &label, color, NodeShape::Rectangle)?;

    let normal_edges = state_data
      .normal
      .iter()
      .map(|&(ref byte_class, to_state)| (Fmt::escape(&format!("{byte_class:#}")), to_state));
    let eoi_edge = state_data.eoi.map(|to_state| (String::from("EOI"), to_state));

    for (edge_label, to_state) in normal_edges.chain(eoi_edge) {
      let to_id = node_id(to_state);
      let edge_id = format!("e{id}{to_id}");
      Fmt::write_node(&mut out, &edge_id, &edge_label, NodeColor::Black, NodeShape::Rhombus)?;
      Fmt::write_link(&mut out, &id, &edge_id)?;
      Fmt::write_link(&mut out, &edge_id, &to_id)?;
    }
  }

  Fmt::write_footer(&mut out)?;

  Ok(out)
}

#[cfg(test)]
mod tests {
  use core::fmt;
  use core::ops::RangeInclusive;
  use std::iter;
  use std::path::PathBuf;

  use proc_macro2::Span;
  use strict_test_support::ComparisonFailure;
  use strict_test_support::TestFailure;
  use strict_test_support::ensure_eq;
  use strict_test_support::ensure_snapshot;

  use super::Dot;
  use super::ExportFormat as _;
  use super::Mermaid;
  use super::export_graph;
  use crate::derive::graph::ByteClass;
  use crate::derive::graph::Config;
  use crate::derive::graph::Graph;
  use crate::derive::leaf::Leaf;
  use crate::derive::pattern::Pattern;
  use crate::derive::pattern::PatternKind;

  /// Result of comparing two values of the same type.
  type Compared<T> = Result<(), Box<ComparisonFailure<T, T>>>;

  /// A byte class rendered as an edge label in DOT and in Mermaid.
  type Labels = [String; 2];

  /// Render the byte class with the bytes in `range` as an edge label in both formats.
  fn labels(range: RangeInclusive<u8>) -> Labels {
    let byte_class = ByteClass {
      ranges: iter::once(range).collect(),
    };
    let rendered = format!("{byte_class:#}");
    [Dot::escape(&rendered), Mermaid::escape(&rendered)]
  }

  /// Expected labels in DOT and in Mermaid.
  fn expected(dot_label: &str, mermaid_label: &str) -> Labels {
    [dot_label.to_owned(), mermaid_label.to_owned()]
  }

  #[test]
  fn range_fmt_single_ascii_byte() -> Compared<Labels> {
    ensure_eq(labels(0x6C..=0x6C), expected("l", "l"), "a printable byte is shown as itself")
      .map(drop)
      .map_err(Box::new)
  }

  #[test]
  fn range_fmt_ascii_bytes() -> Compared<Labels> {
    ensure_eq(
      labels(0x61..=0x7A),
      expected("a..=z", "a..=z"),
      "a printable range is shown with both ends",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn range_fmt_single_escaped_ascii_byte() -> Compared<[Labels; 2]> {
    ensure_eq(
      [labels(0x22..=0x22), labels(0x5C..=0x5C)],
      [expected(r#"\\\""#, r"\\&quot"), expected(r"\\\\", r"\\\\")],
      "quotes and backslashes are escaped once by the byte class and again by the format",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn range_fmt_single_hex_byte() -> Compared<Labels> {
    ensure_eq(labels(0x0A..=0x0A), expected(r"\\n", r"\\n"), "a newline is shown as an escape")
      .map(drop)
      .map_err(Box::new)
  }

  #[test]
  fn range_fmt_hex_bytes() -> Compared<Labels> {
    ensure_eq(
      labels(0x0A..=0x10),
      expected(r"\\n..=\\x10", r"\\n..=\\x10"),
      "unprintable range ends are escaped",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Why exporting a test graph failed.
  #[derive(Debug, thiserror::Error)]
  enum ExportTestError {
    /// A test pattern did not compile.
    #[error("pattern did not compile: {0}")]
    Pattern(String),
    /// The test graph did not compile.
    #[error("graph did not compile: {0}")]
    Graph(String),
    /// A diagram could not be written.
    #[error(transparent)]
    Render(#[from] fmt::Error),
    /// A diagram differs from its snapshot.
    #[error(transparent)]
    Snapshot(#[from] TestFailure),
  }

  /// Compile `patterns` into a graph and compare both diagrams with the `name` snapshots.
  fn ensure_exported(name: &str, patterns: &[&str]) -> Result<(), ExportTestError> {
    let leaves = patterns
      .iter()
      .map(|&source| {
        Pattern::compile(PatternKind::Regex, source, source.to_owned(), true, false).map(|pattern| Leaf::new(Span::call_site(), pattern))
      })
      .collect::<Result<Vec<_>, _>>()
      .map_err(ExportTestError::Pattern)?;
    let graph = Graph::new(leaves, Config {
      utf8_mode: true
    })
    .map_err(ExportTestError::Graph)?;

    let snapshots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    ensure_snapshot(
      &export_graph::<Dot>(&graph)?,
      &snapshots.join(format!("graph_export__{name}-dot.snap")),
      "the DOT diagram matches its snapshot",
    )?;
    ensure_snapshot(
      &export_graph::<Mermaid>(&graph)?,
      &snapshots.join(format!("graph_export__{name}-mmd.snap")),
      "the Mermaid diagram matches its snapshot",
    )?;
    Ok(())
  }

  #[test]
  fn fork() -> Result<(), ExportTestError> {
    ensure_exported("fork", &["[a-y]", "z"])
  }

  #[test]
  fn rope() -> Result<(), ExportTestError> {
    ensure_exported("rope", &["rope"])
  }

  #[test]
  fn rope_with_miss_first() -> Result<(), ExportTestError> {
    ensure_exported("rope_with_miss_first", &["f(ee)?"])
  }

  #[test]
  fn rope_with_miss_any() -> Result<(), ExportTestError> {
    ensure_exported("rope_with_miss_any", &["fe{0,2}"])
  }
}
