# Logos Version Migration Guide

This page contains guidance for migrating between versions of logos that have
major breaking changes.

## Changes in 0.17.0

Logos 0.17.0 contains no `unsafe` code and does not panic on any input. See [Safe Code](./safety.md) for what the lexer checks.

### Breaking Changes

- The `forbid_unsafe` feature was removed from every crate. Remove it from the feature list of your dependency. The behavior it selected is now the only one.
- `Lexer::bump` returns `Result<(), BumpError>`. It used to panic for an offset past the end of the source or inside a UTF-8 code point. A callback that bumps the lexer now handles the result, for example with `lex.bump(n).is_ok()` in a callback that returns `bool`, or with `?` in a callback that returns a `Result`.
- The `extras` field of `Lexer` is private. Use `Lexer::extras` to read the extras, `Lexer::extras_mut` to change them and `Lexer::into_extras` to take them out of the lexer.

  ```diff
  - lex.extras.line += 1;
  + lex.extras_mut().line += 1;
  ```

- `Lexer::range` was removed. Use `Lexer::span`.
- `Source::slice_unchecked` and `Chunk::from_ptr` were removed. `Chunk::from_slice` is available in every build.
- `Source` has two more required methods, `as_slice` and `split_slice`, and `Source::Slice` must implement `Clone` and `Default`, where `Default` is the empty slice. This only concerns code that implements `Source` itself.
- `logos_codegen::generate` returns `Result<TokenStream, GenerateError>`, and `logos_codegen::strip_attributes` returns `Result<TokenStream, syn::Error>`. `GenerateError::messages` lists the errors, and `GenerateError::into_compile_errors` returns the tokens that the derive macro emits for them.
- `logos-cli` exits with status 1 for an input that is not a valid lexer definition. It prints the errors and leaves the output file as it was. It used to write code that fails to compile and exit with status 0.

## Changes in 0.16.0

Logos 0.16.0 was a very large update. As of this writing, the PR changed over
100 files and touches over 1000 lines of code. It fixed a number of long
standing issues related to backtracking and matching state machine soundness.

The update also added some major new features and a handful of breaking changes.

### New Features

- Dot repetitions such as `.*` and `.+` are now supported. Due to the related
  supported pitfalls, they are disallowed by default, but can be used if you pass
  the attribute argument `allow_greedy = true` or if you make them non-greedy.
  For more information, see [Common performance
  pitfalls](./common-regex.md#common-performance-pitfalls).
- Logos now precisely follows regex match semantics. Before 0.16.0, repetitions
  were greedily followed, which would cause no matches where a match should have
  been possible. For example, in 0.15.1, it is impossible to match the pattern
  `a*a` because all `a` bytes are consumed by the repetition. This irregular
  behavior has been fixed in 0.16.0. The behavior should now be identical to the
  `regex` crate with the following assumptions:
  - Every pattern behaves as if it has a start of input anchor (`^`) prepended to it.
  - Unicode word boundaries, some lookaround, and other advanced features not
    supported by the DFA regex engine will cause a compile-time error because
    they cannot be matched by the state machine that logos generates.
- The error token semantics are now precisely defined. See [Error
  semantics](./common-regex.md#error-semantics).
- The new `state_machine_codegen` feature. If you are experiencing issues with
  stack overflows, enabling this feature will solve them. It is slower than the
  default tailcall codegen, but it will never overflow the stack. See [State
  machine codegen](./state-machine-codegen.md).

### Breaking Changes

- The `ignore_ascii_case` attribute was removed. You can switch to using the
  `ignore_case` attribute, which also works on non-unicode patterns. If you
  explicitly want to ignore case for ASCII characters but not others, you will
  have to do it manually using character classes. See [`#[token]` and
  `#[regex]`](attributes/token_and_regex.md).
- The `source` attribute has been removed. You can now use the `utf8` attribute
  to select either `&str` or `&[u8]` as the source type. Custom source types
  are no longer supported. If you need this feature, you can either stay on
  `0.15.1` or contribute an implementation to Logos! For more information on
  `utf8`, see its [`#[logos]`](./attributes/logos.md#custom-source-type).

