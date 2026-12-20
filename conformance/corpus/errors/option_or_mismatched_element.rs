// kind = "error"
// code = "E0308"
// ---
//
// `Option::or` takes one `T`: `fn or(self, optb: Option<T>) -> Option<T>`. The
// argument is exactly `Option<T>` and is never coerced, so `Some("x")` written
// where the receiver is an `Option<u32>` is rustc's `E0308` — a `&str` element
// where a `u32` is wanted.
//
// This is the case that fails if the `or` arm accepts two different element types:
// a selection that read only the tags and copied whichever option won would
// compile a program rustc rejects, and the wrong bytes would print. The positive
// half is `items/option_or_selection.rs`; together they pin `or` to one `T`.
// ---
fn main() {
    let a: Option<u32> = Some(1);
    println!("{}", a.or(Some("x")).unwrap());
}
