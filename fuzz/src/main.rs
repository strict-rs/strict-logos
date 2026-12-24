use afl::fuzz;
use quote::quote;

fn main() {
    fuzz!(|regex: String| {
        let input = quote! {
            enum Token {
                #[regex(#regex)]
                Match,
            }
        };
        drop(logos_codegen::generate(input));
    });
}
