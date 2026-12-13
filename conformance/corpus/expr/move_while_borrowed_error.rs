// kind = "error"
// code = "E0505"
//
// A field moved out of a value a live borrow still holds. The borrow promises the
// storage stays where it is and a move empties it, which rustc refuses with E0505;
// this build's cut answers the same way rather than leaving a reference pointing at
// zeroes.
// ---
struct S {
    v: Vec<u8>,
}

fn main() {
    let s = S { v: vec![2u8; 2] };
    let r = &s;
    let x = s.v;
    println!("{} {}", r.v.len(), x.len());
}
