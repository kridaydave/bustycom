// kind = "pass"
// stdout = "3 4\n"
// exit = 0
//
// A trait declared in a private module and re-exported from the crate root still
// publishes its declaration's provided-method row and carries its default body, so
// a concrete local impl that writes only `to_tokens` runs the declaration's
// `into_token_stream` body across the crate boundary. `quote`'s `ToTokens` is this
// shape.
// ---
use helper::{TokenStream, ToTokens};

struct S;

impl ToTokens for S {
    fn to_tokens(&self, out: &mut TokenStream) {
        out.0.push(3);
        out.0.push(4);
    }
}

fn new_spanned<T: ToTokens>(tokens: T) -> TokenStream {
    tokens.into_token_stream()
}

fn main() {
    let out = new_spanned(S);
    println!("{} {}", out.0[0], out.0[1]);
}
