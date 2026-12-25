<!-- Do not edit; generated file. -->

# `logos-codegen`

Generate a Rust lexer from an enum and its token definitions. The Logos derive macro and command-line tool share this library so that both produce the same implementation.

Use `generate` to run code generation. A tool that also emits the input enum can use `strip_attributes` to remove the macro-specific annotations from that copy.
