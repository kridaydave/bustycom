// kind = "refuse"
// stdout = "a\n"
// exit = 0
// code = "BUSTY002"
//
// `chars()` as a value. rustc hands back a `Chars` iterator; this build has no
// `Iterator` trait and no adapter chain, so `chars` is a `for` head and a use of
// it as a value is refused by name rather than given a type it does not have.
// ---
fn main() {
    let mut chars = "abc".chars();
    println!("{}", chars.next().unwrap());
}
