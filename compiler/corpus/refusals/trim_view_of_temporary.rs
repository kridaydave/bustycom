// The temporary spelling of the same escape: `String::from("ab").trim()` is a view of
// a slot the statement built and frees at its end, which rustc refuses to return with
// E0515. A view taken from a *value* rather than from a place is this frame's, so the
// tail check reads it that way and the answer cannot leave.
//
// Kept beside `trim_view_of_local.rs` rather than folded into it: one is a library
// local and the other a temporary, they take different arms of the check, and a fix
// that closed one and not the other would still pass the other's file.
fn v() -> &'static str {
    String::from("ab").trim()
}

fn main() {
    println!("{}", v());
}
