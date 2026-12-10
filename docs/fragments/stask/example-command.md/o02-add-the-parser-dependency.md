## Add the parser dependency

The `stask` crate already depends on `bpaf` for parsers, on `thiserror` for typed registration errors and on `template-core` for the command context and output:

```toml
[dependencies]
bpaf.workspace = true
thiserror.workspace = true
template-core.workspace = true
template-stask.workspace = true
```
