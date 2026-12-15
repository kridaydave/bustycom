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
// rustc rejects.
//
// The payload is a `String` because a *copied* one is the spelling this row cannot
// carry: under a shared reference a copied payload still binds by value here, so
// `Some(n)` over `&Option<i64>` gives `n: i64` and writing through it is `E0614`
// where rustc says `E0594`. Both compilers refuse that program, and the corpus
// compares codes, so the second spelling is a documented divergence rather than a
// row: it closes when `Shared` can bind `&payload` for a copy, which needs the
// reference-comparison impls (`v < 5` on a `&i64`) this build does not have.
// ---
fn main() {
    let s: Option<String> = Some(String::from("a"));
    match &s {
        Some(t) => t.push('!'),
        None => {}
    }
    println!("{:?}", s);
}
