// kind = "pass"
// stdout = "0 0 0 0 0 0\n"
// exit = 0
// ---
// The empty array literal `[]` takes its element type from the position it sits in,
// exactly as rustc's `E0282`-free inference does: a `let` annotation, a `&[T]` and a
// `&mut [T]` binding, the two arms of a join whose binding carries the length, a
// return type and a `const` item. Nothing here counts a length — every reading is
// zero — so the case pins that the element and the length are the position's, not a
// value's.
fn none() -> [i64; 0] {
    []
}

const EMPTY: [u8; 0] = [];

fn main() {
    let a: [i64; 0] = [];
    let s: &[u8] = &[];
    let m: &mut [u8] = &mut [];
    let j: [u8; 0] = if a.len() == 0 { [] } else { [] };
    println!("{} {} {} {} {} {}", a.len(), s.len(), m.len(), j.len(), none().len(), EMPTY.len());
}
