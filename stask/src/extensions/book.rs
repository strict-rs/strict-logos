//! Repository-specific build of the handbook.

use strict_standard::Workspace;
use template_core::cli::context::CommandContext;
use template_core::sys::process::ToolColor;

use super::command;

/// The mdBook project of the handbook, relative to the repository root.
const BOOK_ROOT: &str = "book";

/// Build the handbook with mdBook.
///
/// mdBook runs every output that `book/book.toml` configures, which includes the link check.
///
/// # Errors
///
/// Returns a typed process failure when mdBook cannot be started or the build
/// fails.
#[allow(
  clippy::single_call_fn,
  reason = "the named handler keeps the handbook build as one extension operation beside its tests"
)]
pub(super) fn run(context: &CommandContext<impl Workspace>) -> template_core::Result<()> {
  command::run(
    context,
    "mdbook",
    &command::arguments(["build", BOOK_ROOT]),
    ToolColor::EnvOnly,
    None,
    &[],
  )
}

#[cfg(test)]
/// Command-planning tests for the handbook build.
mod tests {
  use strict_standard::OutputPolicy;
  use strict_test_support::EffectEvent;
  use strict_test_support::ensure_that;
  use template_core::sys::process::ToolColor;

  use super::run;
  use crate::extensions::command;
  use crate::extensions::test_support::Execution;
  use crate::extensions::test_support::ExtensionTestFailure;
  use crate::extensions::test_support::recording_context;

  #[test]
  fn builds_the_handbook_from_the_repository_root_and_reports_a_failed_build() -> Result<(), ExtensionTestFailure<(Execution, Execution)>> {
    let (context, effects) = recording_context(&[0])?;
    let result = run(&context);
    let expected = context.process_request(
      "mdbook",
      &command::arguments(["build", "book"]),
      ToolColor::EnvOnly,
      OutputPolicy::Inherit,
      OutputPolicy::Inherit,
      &[],
    );
    let (failing_context, failing_effects) = recording_context(&[101])?;
    let failed_result = run(&failing_context);
    ensure_that(
      ((result, effects), (failed_result, failing_effects)),
      "the handbook build must run `mdbook build book` once in the invoking directory and turn a failed build into a failure naming mdBook",
      |observed| {
        observed.0.0.is_ok()
          && observed.0.1.events() == [EffectEvent::Process(expected)]
          && observed.1.0.as_ref().is_err_and(|error| error.to_string().contains("mdbook"))
          && observed.1.1.events().len() == 1
      },
    )
    .map(drop)
    .map_err(Into::into)
  }
}
