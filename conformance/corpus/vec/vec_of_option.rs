// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// A vector whose element is an `Option`: rustc builds it and prints the length,
// and so does this build now — the row is promoted from `refuse`.
//
// It was refused by name because an element was carried without indirection
// (`ElemTy` had no container variant), and the refusal named the payload the same
// way whichever spelling wrote it. A nested option's payload is carried in the
// store's pointee row now, so the element is the option's own layout, tag beside
// payload, and the imported spelling beside the bare one both compile. The
// refusal was the record and the row it retires is `refuse`→`pass`.
// ---
use std::option::Option;

fn main() {
    let mut v: Vec<Option<u8>> = Vec::new();
    v.push(Some(1u8));
    println!("{}", v.len());
}
