// kind = "pass"
// stdout = "5 6\n"
// exit = 0
//
// A box of an *instantiated* struct over the parameter: `Box<Node<T>>` as a field.
// The pointee is not the bare parameter but a declared type whose own field is one,
// and the pointee row the field holds is the instance (`Node<i64>`, `Node<u8>`), not
// the template. Before, this was `E0282` at the construction: `Box::new` answers the
// type of the value it was handed, and against a field whose type is `Box<Node<T>>`
// that question was left open instead of settling the field's own argument.
//
// Two instantiations again, and the second is the one that would lie: an `u8` read
// through a pointee still carrying `Node<i64>` would print bytes of the neighbouring
// allocation.
// ---
struct Node<T> {
    v: T,
}

struct Holder<T> {
    v: Box<Node<T>>,
}

fn main() {
    let h = Holder { v: Box::new(Node { v: 5i64 }) };
    let g = Holder { v: Box::new(Node { v: 6u8 }) };
    println!("{} {}", h.v.v, g.v.v);
}
