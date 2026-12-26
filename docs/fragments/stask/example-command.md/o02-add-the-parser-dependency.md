## Add the parser dependency

Reuse the dependencies in the independent `stask/Cargo.toml` when adding a command beside `book` and `check-nostd`. Keep `publish = false`. Match the `bpaf` and `template-core` sources used by `template-stask` so the parser and handler share types. Check each provider on its declared index before refreshing `stask/Cargo.lock`.

```toml
[dependencies]
bpaf = { version = "0.10.2", registry = "cargo-strict", default-features = false }
template-core = { version = "0.17.2", registry = "cargo-strict" }
template-stask = { version = "0.17.2", registry = "cargo-strict" }
thiserror = { version = "2.1.2", registry = "cargo-strict", default-features = false }
```

Let the checked error runtime select its compatible derive on the same registry. Keep Taplo on the local checked lexer so its callbacks can handle `BumpError`.
