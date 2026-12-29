// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// A trait declared in a private module and re-exported from the crate root still
// publishes its declaration's provided-method row and carries its default body, so
// a concrete local impl that writes only `to_tokens` runs the declaration's
// `into_token_stream` body across the crate boundary. `quote`'s `ToTokens` is this
// shape.
// ---
use helper::ToTokens;

struct S;

impl ToTokens for S {
    fn to_tokens(&self) -> i32 {
        3
    }
}

fn new_spanned<T: ToTokens>(tokens: T) -> i32 {
    tokens.into_token_stream()
}

fn main() {
    println!("{}", new_spanned(S));
}
