<!-- Do not edit; generated file. -->

# `logos-derive`

This procedural macro implements `#[derive(Logos)]`. It passes the enum's tokens to `logos-codegen` and returns the resulting lexer implementation to the compiler.

Application code can import `logos::Logos` and declare token strings or regular expressions on the enum variants. The `logos` crate supplies the lexer API used by the expansion.
