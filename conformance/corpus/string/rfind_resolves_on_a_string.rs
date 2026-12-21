// kind = "pass"
// stdout = "Some(5)\n"
// exit = 0
//
// The witness that `String::rfind` **resolves**: on `"héllo wörld"` the last `o` is
// at byte 5 (`é` is two bytes), printed as `Some(5)`, the same bytes rustc prints.
// `#1651` removed `rfind` from the "not implemented" list in anticipation of this
// PR, but until it landed the call still answered `E0599: no method named rfind` —
// this case and `rfind_resolves_on_a_str` are the witnesses for both.
// ---
fn main() {
    let s = String::from("héllo wörld");
    println!("{:?}", s.rfind('o'));
}
