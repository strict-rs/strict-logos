<!-- Do not edit; generated file. -->

# `logos-cli`

Inspect the Rust code generated for a Logos lexer. Supply a source file containing one enum that derives `Logos`. The command emits the enum with its Logos attributes removed, followed by the generated lexer implementation.

Use the output to inspect token matching and generated control flow when diagnosing a lexer. Keep changes to token definitions in the source enum.
