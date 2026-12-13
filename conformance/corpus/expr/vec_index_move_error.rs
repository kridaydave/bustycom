// kind = "error"
// code = "E0507"
//
// `v[0]` where the element owns a buffer: an index reads *through* the vector, and
// the read has nowhere to put the element — the vector still owns what its slot
// holds. rustc refuses with E0507 ("cannot move out of index of `Vec<Bag>`") and
// master copied the element, so `b` and the vector's slot both owned one buffer and
// the second free was `free(): double free detected`.
//
// Borrow the element instead — `&v[0]` — which is what the caller of an index wants
// whenever it is not taking the element out of the container.
// ---
struct Bag {
    v: Vec<u8>,
}

fn main() {
    let mut v: Vec<Bag> = Vec::new();
    v.push(Bag { v: vec![1u8; 3] });
    let b = v[0];
    println!("{}", b.v.len());
}
