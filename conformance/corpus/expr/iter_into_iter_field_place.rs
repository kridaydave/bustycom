// kind = "pass"
// stdout = "5\n"
// exit = 0
// ---
// `self.items.into_iter()` inside a method that takes `self` by value: the
// receiver is a field of a place, and the call takes the field's value out of
// it. A method's receiver is read without being moved (the method is not chosen
// yet), so the field arrives here as a read; the call's own receiver is by
// value, so what moves is the field — the read and the cut `let v = self.items;`
// lowers to, with the parent's glue stepping over the slot the move emptied.
//
// proc-macro2's `impl IntoIterator for RcVecBuilder<T>` is this shape, and
// refusing it refused quote, syn, serde_derive, clap_derive and serde behind it.
// The element owns a buffer so the cut is not a formality: a second owner would
// free the strings twice.
struct Holder {
    items: Vec<String>,
}

impl Holder {
    fn into_items(self) -> std::vec::IntoIter<String> {
        self.items.into_iter()
    }
}

fn main() {
    let holder = Holder { items: vec!["ab".to_string(), "cde".to_string()] };
    let mut total = 0;
    for item in holder.into_items() {
        total += item.len();
    }
    println!("{}", total);
}
