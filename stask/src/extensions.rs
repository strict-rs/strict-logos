//! Consumer-owned extension registry for `just x <name>` commands.

/// Handbook build extension.
mod book;
/// Bare-metal build extension for the `no_std` test crate.
mod check_nostd;
/// Child-process planning shared by the extension handlers.
mod command;
#[cfg(test)]
/// Deterministic effect recorder shared by extension behavior tests.
mod test_support;

use bpaf::Parser as _;
use bpaf::pure;
use strict_standard::Workspace;
use template_core::cli::context::CommandContext;
use template_stask::ExtensionCommandRegistrationError;
use template_stask::ExtensionCommandSet;
use template_stask::RegistryError;

/// Every repository-specific extension command.
#[derive(Clone, Copy, Debug)]
pub enum ProjectCommand {
  /// Build the `no_std` test crate for a target without `std`, with each of its features.
  CheckNostd,
  /// Build the handbook.
  Book,
}

/// Failure to register this repository's extension commands.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RegistrationError {
  /// One nested command has invalid metadata.
  #[error(transparent)]
  Command(#[from] Box<ExtensionCommandRegistrationError<(), ProjectCommand>>),
  /// The `x` router rejected the complete command set.
  #[error(transparent)]
  Registry(#[from] Box<RegistryError<ProjectCommand>>),
}

/// Dispatch one parsed repository command through the shared command context.
#[allow(
  clippy::single_call_fn,
  reason = "the registry callback keeps the ProjectCommand dispatch match explicit and exhaustive"
)]
fn execute(command: ProjectCommand, context: &CommandContext<impl Workspace>) -> template_core::Result<()> {
  match command {
    ProjectCommand::CheckNostd => check_nostd::run(context),
    ProjectCommand::Book => book::run(context),
  }
}

/// Build this repository's guarded extension registry.
///
/// # Errors
///
/// Returns [`RegistrationError::Command`] if any command metadata is invalid, or
/// [`RegistrationError::Registry`] if a nested command name is reserved or duplicated.
#[allow(
  clippy::single_call_fn,
  reason = "the public constructor is the crate facade and contract-test seam for extension composition"
)]
pub fn commands() -> Result<ExtensionCommandSet, RegistrationError> {
  let check_nostd = template_stask::extension_command(
    "check-nostd",
    "Build the no_std test crate for thumbv7em-none-eabi with each of its features",
    pure(()).to_options(),
    |()| ProjectCommand::CheckNostd,
  )
  .map_err(Box::new)?;
  let book = template_stask::extension_command("book", "Build the handbook with mdBook", pure(()).to_options(), |()| {
    ProjectCommand::Book
  })
  .map_err(Box::new)?;

  template_stask::registry("strict-logos extensions", vec![check_nostd, book], execute).map_err(Into::into)
}

#[cfg(test)]
mod tests {
  use strict_test_support::ensure_that;
  use template_core::CoreError;

  use super::ProjectCommand;
  use super::execute;
  use super::test_support::Execution;
  use super::test_support::ExtensionTestFailure;
  use super::test_support::recording_context;

  /// Every extension variant with the number of child processes it runs when all of them succeed.
  const COMMANDS: [(ProjectCommand, usize); 2] = [(ProjectCommand::CheckNostd, 3), (ProjectCommand::Book, 1)];

  #[test]
  fn project_dispatcher_routes_every_extension_and_preserves_fail_fast_errors() -> Result<(), ExtensionTestFailure<Execution<(), CoreError>>>
  {
    for (command, expected_processes) in COMMANDS {
      let (context, effects) = recording_context(&[0, 0, 0])?;
      let result = execute(command, &context);
      drop(ensure_that(
        (result, effects),
        "each repository extension variant must succeed with its complete child-command sequence",
        |observed| observed.0.is_ok() && observed.1.process_requests().len() == expected_processes,
      )?);
    }

    for (command, _) in COMMANDS {
      let (context, effects) = recording_context(&[13])?;
      let result = execute(command, &context);
      drop(ensure_that(
        (result, effects),
        "each failed repository extension must propagate its first child-process failure and stop",
        |observed| observed.0.is_err() && observed.1.process_requests().len() == 1,
      )?);
    }
    Ok(())
  }
}
