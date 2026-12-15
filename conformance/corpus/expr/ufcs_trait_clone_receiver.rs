// kind = "pass"
// stdout = "hi hi\n"
// exit = 0
//
// `Clone::clone(&s)` with `s: String`. rustc unifies the declared `&Self` with
// the argument's `&String` and settles Self at String, so the call clones the
// string; this build took the argument's type as `Self` and asked whether
// `&String: Clone`. The annotation is the claim: a call that answered `&String`
// would not compile, and one that printed from a cloned reference would still
// name the wrong type.
// ---
fn main() {
    let s = String::from("hi");
    let t: String = Clone::clone(&s);
    println!("{} {}", t, s);
}
