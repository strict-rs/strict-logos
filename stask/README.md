<!-- Do not edit; generated file. -->

# stask

This crate is the consumer-compiled repository-specific extension seam. It exposes only the guarded `x` router; every standard repository workflow is provided by the installed `template` binary and reached through the root `justfile`.

`template-stask` tests the shared runner. The tests in this crate cover the registry and the commands it registers.

## Commands

Run both from the repository root.

- `just x check-nostd` builds the standalone crate in `tests/target-cfg` for `thumbv7em-none-eabi` in release mode, once without features and once for each of `debug` and `state_machine_codegen`. `RUSTFLAGS` is `-D warnings`, so a warning fails the build. The target must be installed (`rustup target add thumbv7em-none-eabi`).
- `just x book` runs `mdbook build book`, which also runs the link check that `book/book.toml` configures. `mdbook` and `mdbook-linkcheck2` must be installed.

Each command lives in its own module under `stask/src/extensions/`, beside the shared `command` helper that runs a required child process and the `test_support` fixtures.
