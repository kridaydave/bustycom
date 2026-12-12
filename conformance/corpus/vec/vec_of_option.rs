// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// A vector whose element is an `Option`: rustc builds it and prints the length.
// This build's element is carried without indirection (`ElemTy` has no container
// variant), so the shape is refused by name — under the imported spelling too,
// which is the point: the refusal names the payload the same way whichever
// spelling wrote it. The named refusal is the record; retiring it means
// supporting a vector of aggregate elements, which is its own change.
// ---
use std::option::Option;

fn main() {
    let mut v: Vec<Option<u8>> = Vec::new();
    v.push(Some(1u8));
    println!("{}", v.len());
}
