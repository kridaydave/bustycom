// kind = "pass"
// stdout = "4 2\n"
// exit = 0
//
// The local form, a `let` bound from `h.v`: the field leaves the binding, and the
// binding's drop releases only the field the move did not take.
// ---
struct H {
    tag: Vec<u8>,
    v: Vec<u8>,
}

fn main() {
    let h = H { tag: vec![0u8; 2], v: vec![3u8; 4] };
    let v = h.v;
    println!("{} {}", v.len(), h.tag.len());
}
