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
