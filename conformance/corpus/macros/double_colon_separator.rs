// kind = "pass"
// stdout = "9223372036854775807\n"
// exit = 0
//
// a repetition separator is one logical token, and `::` is written as two marks:
// `$($s:ident)::+` separates path segments. `serde`'s `declare_error_trait!` uses
// `$(+ $($supertrait:ident)::+)*` this way.
// ---
macro_rules! path { ($($s:ident)::+) => { $($s)::+ } }
fn main() { println!("{}", path!(i64::MAX)); }
