<!-- Do not edit; generated file. -->

# Worked `just x` Extension Command

The repository registers `book` and `check-nostd` under `just x`. The installed `template` binary owns the standard workflows.

This example adds `just x release-notes -- --since <REF>` without changing the `justfile`, the installed catalog, or any reusable workflow crate.

## Add the parser dependency

Reuse the dependencies in the independent `stask/Cargo.toml` when adding a command beside `book` and `check-nostd`. Keep `publish = false`. Match the `bpaf` and `template-core` sources used by `template-stask` so the parser and handler share types. Check each provider on its declared index before refreshing `stask/Cargo.lock`.

```toml
[dependencies]
bpaf = { version = "0.10.1", registry = "cargo-strict", default-features = false }
template-core = { version = "0.17.1", registry = "cargo-strict" }
template-stask = { version = "0.17.1", registry = "cargo-strict" }
thiserror = { version = "2.1.2", registry = "cargo-upgrade", default-features = false }
```

Use `cargo-upgrade` for the bootstrap error derive until the compatible runtime and its exact derive are available on `cargo-strict`. Keep Taplo on the local checked lexer so its callbacks can handle `BumpError`.

## Register the command

Add the parser, command variant, and handler to the existing registry in `stask/src/extensions.rs`. Keep the existing commands and their tests. The example shows the new command in isolation.

```rust
//! Consumer-owned registry for `just x <name>` commands.

use bpaf::Parser as _;
use bpaf::construct;
use bpaf::long;
use template_core::cli::output::plain;
use template_stask::ExtensionCommandRegistrationError;
use template_stask::ExtensionCommandSet;
use template_stask::RegistryError;

/// Arguments accepted by the release-note extension.
#[derive(Clone, Debug)]
pub struct ReleaseNotes {
  /// Base Git reference to compare against.
  since: String,
}

/// Every repository-specific extension command.
#[derive(Clone, Debug)]
pub enum ProjectCommand {
  /// Generate release notes from Git history.
  ReleaseNotes(ReleaseNotes),
}

/// Registration failures retain the parser or registry that was rejected.
#[derive(Debug, thiserror::Error)]
pub enum RegistrationError {
  /// The release-note parser could not be registered.
  #[error(transparent)]
  Parser(Box<ExtensionCommandRegistrationError<ReleaseNotes, ProjectCommand>>),
  /// The extension router could not be built.
  #[error(transparent)]
  Registry(Box<RegistryError<ProjectCommand>>),
}

/// Build the repository extension registry.
///
/// # Errors
///
/// Returns a typed metadata or duplicate-name error before runner construction.
pub fn commands() -> Result<ExtensionCommandSet, RegistrationError> {
  let since = long("since")
    .help("Base Git reference to compare against")
    .argument::<String>("REF")
    .fallback("HEAD".to_owned());
  let options = construct!(ReleaseNotes {
    since
  })
  .to_options();
  let release_notes = template_stask::extension_command(
    "release-notes",
    "Generate release notes from Git history",
    options,
    ProjectCommand::ReleaseNotes,
  )
  .map_err(|error| RegistrationError::Parser(Box::new(error)))?;

  template_stask::registry(
    "strict-logos extensions",
    vec![release_notes],
    |command, context| match command {
      ProjectCommand::ReleaseNotes(ReleaseNotes {
        since,
      }) => context.stdout(&plain(format!(
        "building release notes since {since} from {}",
        context.invocation_dir().display()
      ))),
    },
  )
  .map_err(RegistrationError::Registry)
}
```

## Run the extension

The existing recipe forwards the directory from which `just` was invoked and places extension-owned dashed options after the passthrough separator:

```bash
just x release-notes -- --since v1.2.0
```

Per-command help and parser failures use the shared `bpaf` renderer:

```bash
just x release-notes -- --help
```

Direct `stask` invocation remains guarded. Use `just x` locally; CI may invoke the extension runner with its existing `CI` signal.
