// kind = "error"
// code = "E0308"
//
// ---
// The other side of `borrow/let_deref_coercion_chain.rs`: the chain reaches
// `str` from `&&String`, and it does not reach `&str`. Dereferencing a `String`
// gives `str`, so `&&&String` walks to `&&String`, `&String`, `String`, `str` —
// and `&&str` is none of them. rustc answers `E0308` and names both references,
// and a `let` site that accepted the next reference out would store a `&str`
// where a `&&str` was written.
fn main() {
    let s = String::from("x");
    let a: &String = &s;
    let b: &&String = &a;
    let r: &&str = b;
    println!("{}", r);
}
