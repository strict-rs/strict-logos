//! Repository-specific build of the `no_std` test crate for a target without `std`.

use std::path::Path;

use strict_standard::EnvironmentChange;
use strict_standard::Workspace;
use template_core::cli::context::CommandContext;
use template_core::cli::output::StatusKind;
use template_core::cli::output::plain;
use template_core::sys::process::ToolColor;

use super::command;

/// The standalone crate that must compile without `std` and without an allocator. It is a
/// workspace of its own, so Cargo runs inside it.
const CRATE_ROOT: &str = "tests/target-cfg";

/// A bare-metal target, for which no `std` exists.
const TARGET: &str = "thumbv7em-none-eabi";

/// Build the crate for the bare-metal target with every feature configuration.
///
/// Warnings are errors, so a lint that only fires without `std` fails the command.
///
/// # Errors
///
/// Returns a typed process failure when any feature configuration fails to
/// build, or an output failure when a status line cannot be written.
#[allow(
  clippy::single_call_fn,
  reason = "the named handler keeps the complete no_std feature matrix as one extension operation"
)]
pub(super) fn run(context: &CommandContext<impl Workspace>) -> template_core::Result<()> {
  let environment = [EnvironmentChange::Set {
    name:  "RUSTFLAGS".into(),
    value: "-D warnings".into(),
  }];
  for features in FeatureSet::ALL {
    context.status(StatusKind::Info, plain(format!("check-nostd: {}", features.label())))?;
    command::run(
      context,
      "cargo",
      &features.arguments(),
      ToolColor::CargoGlobal,
      Some(Path::new(CRATE_ROOT)),
      &environment,
    )?;
  }
  Ok(())
}

/// One required feature configuration of the `no_std` test crate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FeatureSet {
  /// No optional feature.
  Plain,
  /// Debug output of the derive macro.
  Debug,
  /// The state-machine code generator in place of the tail-call one.
  StateMachineCodegen,
}

impl FeatureSet {
  /// Every feature configuration in stable execution order.
  const ALL: [Self; 3] = [Self::Plain, Self::Debug, Self::StateMachineCodegen];

  /// The feature this configuration enables, if any.
  const fn feature(self) -> Option<&'static str> {
    match self {
      Self::Plain => None,
      Self::Debug => Some("debug"),
      Self::StateMachineCodegen => Some("state_machine_codegen"),
    }
  }

  /// Name of this configuration in the status line printed before its build.
  #[allow(
    clippy::single_call_fn,
    reason = "the status label is derived from the same feature choice as the Cargo arguments"
  )]
  fn label(self) -> &'static str {
    self.feature().unwrap_or("no features")
  }

  /// Build the Cargo argument vector for this configuration.
  #[allow(
    clippy::single_call_fn,
    reason = "the independently tested planner keeps feature-enum policy separate from process execution"
  )]
  fn arguments(self) -> Vec<String> {
    let mut arguments = command::arguments(["build", "--target", TARGET, "--release", "--no-default-features"]);
    if let Some(feature) = self.feature() {
      arguments.extend(command::arguments(["--features", feature]));
    }
    arguments
  }
}

#[cfg(test)]
/// Command-planning tests for the `no_std` feature matrix.
mod tests {
  use std::fmt::Debug;
  use std::path::PathBuf;

  use strict_standard::EnvironmentChange;
  use strict_test_support::EffectEvent;
  use strict_test_support::ensure_eq;
  use strict_test_support::ensure_that;

  use super::FeatureSet;
  use super::run;
  use crate::extensions::test_support::Execution;
  use crate::extensions::test_support::ExtensionTestFailure;
  use crate::extensions::test_support::recording_context;

  /// Pin the complete feature-matrix command contract.
  #[test]
  fn plans_every_no_std_feature_configuration() -> Result<(), impl Debug> {
    let planned = FeatureSet::ALL.into_iter().map(FeatureSet::arguments).collect::<Vec<_>>();
    let expected = [
      vec!["build", "--target", "thumbv7em-none-eabi", "--release", "--no-default-features"],
      vec![
        "build", "--target", "thumbv7em-none-eabi", "--release", "--no-default-features", "--features", "debug",
      ],
      vec![
        "build", "--target", "thumbv7em-none-eabi", "--release", "--no-default-features", "--features", "state_machine_codegen",
      ],
    ]
    .into_iter()
    .map(|arguments| arguments.into_iter().map(str::to_owned).collect::<Vec<_>>())
    .collect::<Vec<_>>();
    ensure_eq(
      planned,
      expected,
      "the no_std matrix must build the plain crate and each of its features",
    )
    .map(drop)
  }

  #[test]
  fn builds_every_configuration_in_the_crate_with_warnings_denied_and_stops_at_the_first_failure()
  -> Result<(), ExtensionTestFailure<(Execution, Execution)>> {
    let (context, effects) = recording_context(&[0, 0, 0])?;
    let result = run(&context);
    let (failing_context, failing_effects) = recording_context(&[0, 19])?;
    let failed_result = run(&failing_context);
    let denied_warnings = EnvironmentChange::Set {
      name:  "RUSTFLAGS".into(),
      value: "-D warnings".into(),
    };
    ensure_that(
      ((result, effects), (failed_result, failing_effects)),
      "the matrix must run every Cargo configuration inside the standalone crate with warnings denied, and stop at a failed debug \
       configuration before the state-machine build",
      |observed| {
        let completed_events = observed.0.1.events();
        let failed_events = observed.1.1.events();
        observed.0.0.is_ok()
          && completed_events.len() == FeatureSet::ALL.len()
          && completed_events.iter().all(|event| {
            matches!(event, EffectEvent::Process(request) if request.program == "cargo"
              && request.current_dir == Some(PathBuf::from("tests/target-cfg"))
              && request.environment.contains(&denied_warnings))
          })
          && observed.1.0.is_err()
          && failed_events.len() == 2
          && failed_events.get(1).is_some_and(
            |event| matches!(event, EffectEvent::Process(request) if request.arguments.iter().any(|argument| argument == "debug")),
          )
      },
    )
    .map(drop)
    .map_err(Into::into)
  }
}
