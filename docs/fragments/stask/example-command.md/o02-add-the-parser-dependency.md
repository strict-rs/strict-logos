## Add the parser dependency

Extend `[dependencies]` in the independent `stask/Cargo.toml`. Keep `publish = false`. If the tests already use `template-core`, move its declaration from `[dev-dependencies]` when the handler needs it at runtime. Match the `bpaf` and `template-core` sources used by `template-stask` so the parser and handler share types. Check each provider on its declared index before refreshing `stask/Cargo.lock`. The runner prefers strict packages at every product stage. During initial publication, a compatible upgrade provider can supply a package that has no strict release yet.

```toml
[dependencies]
bpaf = { version = "0.10.1", registry = "cargo-strict", default-features = false }
template-core = { version = "0.17.1", registry = "cargo-strict" }
template-stask = { version = "0.17.1", registry = "cargo-strict" }
thiserror = { version = "2.1.2", registry = "cargo-upgrade" }
```

Keep the upgrade runtime with its exact upgrade derive. Once the strict runtime and a compatible derive are available, select `cargo-strict` for the runtime and let its `~2.1.2` requirement select the derive. Redirect incoming requests for the runtime, remove any same-index redirects, and refresh the runner lock.
