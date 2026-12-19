// kind = "refuse"
// code = "BUSTY002"
// stdout = "4\n"
// exit = 0
//
// The other half of `generic_method_row_crosses`, and the direction that costs a
// crate if it is wrong: a generic method whose body the side file **cannot carry**
// is withheld by name, never published to fail at the call.
//
// `Extend::extend` is the shape the field's crates write — `proc-macro2`'s
// `impl Extend<TokenTree> for TokenStream`, which `quote` calls at
// `to_tokens.rs:275`. Its body is a `for` loop over the method's own type
// parameter, which this build's abstract check cannot answer, so the row is
// withheld and the dependent's refusal names the statement:
//
//   `helper` exports `S::extend`, which is a generic item whose side body file
//   carries no body for it: it does not check with its own parameters in place of
//   the arguments: a `for` loop over `{type parameter}` …
//
// rustc builds and runs it, which is why this is a named refusal rather than an
// `E0599` about a method the crate exports.
// ---
fn main() {
    let mut s = helper::S(1);
    s.extend(core::iter::once(3u8));
    println!("{}", s.0);
}
