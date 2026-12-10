# JSON parser with borrowed values

The previous parser owned its data by allocating strings. This can require quite
some memory space, and using borrowed string slices can help use saving space, while
also maybe increasing performances.

If you are familiar with Rust's concept of lifetimes,
using `&str` string slices instead of owned `String`
is straightforward:

```diff
@ 58c54
- enum Token {
+ enum Token<'source> {
@ 97,98c93,94
-   #[regex(r#""([^"\\\x00-\x1F]|\\(["\\bnfrt/]|u[a-fA-F0-9]{4}))*""#, |lex| lex.slice().to_owned())]
-   String(String),
+   #[regex(r#""([^"\\\x00-\x1F]|\\(["\\bnfrt/]|u[a-fA-F0-9]{4}))*""#, |lex| lex.slice())]
+   String(&'source str),
@ 105c101
- enum Value {
+ enum Value<'source> {
@ 113c109
-   String(String),
+   String(&'source str),
@ 117c113
-   Object(BTreeMap<String, Self>),
+   Object(BTreeMap<&'source str, Self>),
@ 136c132
- impl fmt::Display for Value {
+ impl fmt::Display for Value<'_> {
@ 142c138
-       Self::String(ref text) => f.write_str(text),
+       Self::String(text) => f.write_str(text),
@ 151c147
- fn parse_value(lexer: &mut Lexer<'_, Token>) -> Result<Value, ParseError> {
+ fn parse_value<'source>(lexer: &mut Lexer<'source, Token<'source>>) -> Result<Value<'source>, ParseError> {
@ 170c166
- fn parse_array(lexer: &mut Lexer<'_, Token>) -> Result<Value, ParseError> {
+ fn parse_array<'source>(lexer: &mut Lexer<'source, Token<'source>>) -> Result<Value<'source>, ParseError> {
@ 219c215
- fn parse_object(lexer: &mut Lexer<'_, Token>) -> Result<Value, ParseError> {
+ fn parse_object<'source>(lexer: &mut Lexer<'source, Token<'source>>) -> Result<Value<'source>, ParseError> {
```

The above code shows the lines you need to change from the previous example
to use borrowed data.

Finally, we provide you the full code that you should be able to run with[^1]:
```bash
cargo run --example json-borrowed examples/example.json
```

[^1] You first need to clone [this repository](https://github.com/maciejhirsz/logos).

```rust,no_run,noplayground
{{#include ../../../examples/json_borrowed.rs:all}}
```
