// kind = "pass"
// stdout = "vec_same=true vec_diff=false array_same=true array_diff=false\nnested_same=true nested_diff=false\nmixed_same=true mixed_diff=false\n"
// exit = 0
//
// A `#[derive(PartialEq)]` over a field whose element owns a buffer — clap_lex's
// `RawArgs { items: Vec<OsString> }` at `src/lib.rs:128`.
//
// The derive walks a vector element by element, and it used to write the element
// **out** of the index: `self.items[i]` against `other.items[i]`. Both sides are
// places behind `&self` and `&other`, and an element that owns storage cannot be
// read out of an index at all, so the impl refused its own body with `E0507:
// cannot move out of index of Vec<OsString>`. Compared through the place instead —
// `&(a[i])` against `&(b[i])` — the element's own `PartialEq` answers, which is the
// same forwarding the reference arm of the walk already made. A copied element
// keeps the direct spelling, so nothing that compiled before takes a different path.
// ---
use std::ffi::OsString;

#[derive(PartialEq, Eq)]
struct Raw { items: Vec<OsString> }

#[derive(PartialEq)]
struct Pair { items: [OsString; 2] }

#[derive(PartialEq)]
struct Word { at: usize, text: OsString }

#[derive(PartialEq)]
struct Words { items: Vec<Word> }

fn main() {
    let a = Raw { items: vec![OsString::from("a"), OsString::from("b")] };
    let b = Raw { items: vec![OsString::from("a"), OsString::from("b")] };
    let c = Raw { items: vec![OsString::from("a"), OsString::from("c")] };
    let p = Pair { items: [OsString::from("x"), OsString::from("y")] };
    let q = Pair { items: [OsString::from("x"), OsString::from("y")] };
    let r = Pair { items: [OsString::from("x"), OsString::from("z")] };
    println!("vec_same={} vec_diff={} array_same={} array_diff={}", a == b, a == c, p == q, p == r);

    let w1 = Words { items: vec![Word { at: 1, text: OsString::from("t") }] };
    let w2 = Words { items: vec![Word { at: 1, text: OsString::from("t") }] };
    let w3 = Words { items: vec![Word { at: 1, text: OsString::from("u") }] };
    println!("nested_same={} nested_diff={}", w1 == w2, w1 == w3);

    let m1 = Words { items: vec![Word { at: 1, text: OsString::from("t") }, Word { at: 2, text: OsString::from("u") }] };
    let m2 = Words { items: vec![Word { at: 1, text: OsString::from("t") }] };
    let m3 = Words { items: vec![Word { at: 1, text: OsString::from("t") }, Word { at: 2, text: OsString::from("u") }] };
    println!("mixed_same={} mixed_diff={}", m1 == m3, m1 == m2);
}
