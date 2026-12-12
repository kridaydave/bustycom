// kind = "error"
// code = "E0308"
//
// TLDR: a crate that declares its own `Option` shadows the prelude's, so a bare
// `Some(..)` — still the prelude's variant — is a different type.
//
// rustc lets a crate shadow a prelude name, and the shadowing is total for the
// *type* while `Some`/`None` keep coming from the prelude. The two are then
// distinct types and the annotation is `E0308`; this build reads the crate's own
// enum at the annotation and the prelude's option at the value, and says the
// same thing rather than papering over the disagreement.
// ---
enum Option<T> {
    Some(T),
    None,
}

fn main() {
    let x: Option<i32> = Some(1);
    let _ = x;
}
