// kind = "pass"
// stdout = "a\n"
// exit = 0
//
// `chars()` as a value. rustc hands back a `Chars` iterator; this build has no
// `Iterator` trait, so the floor's `Chars` carries its own inherent `next` and
// a value a caller walks itself steps the same way a `for` head over it does.
// ---
fn main() {
    let mut chars = "abc".chars();
    println!("{}", chars.next().unwrap());
}
