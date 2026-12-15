// kind = "error"
// code = "E0596"
//
// A write through a payload bound out of a shared reference: `match &s` gives
// `Some(t)` a `&String`, and `t.push` would write through the `&` the scrutinee
// is. rustc refuses with `E0596` ("cannot borrow `*t` as mutable, as it is behind
// a `&` reference"), and so does this build, so a shared and a `&mut` scrutinee
// are told apart rather than everything binding one way.
//
// This is the case beside `expr/match_ref_mut_payload.rs`: the same arm with the
// same receiver, and only the `mut` on the scrutinee's `&` differs. A build that
// answered the binding mode by handing out `&mut` for both would accept a program
// rustc rejects; one that bound the payload by value refused this program with
// `E0614` instead, which is the wrong diagnostic for the reader and the wrong
// code for a build system that reads rustc's.
// ---
fn main() {
    let s: Option<String> = Some(String::from("a"));
    match &s {
        Some(t) => t.push('!'),
        None => {}
    }
    println!("{:?}", s);
}
