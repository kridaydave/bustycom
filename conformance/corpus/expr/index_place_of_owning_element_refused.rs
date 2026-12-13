// kind = "refuse"
// code = "BUSTY002"
// stdout = "3 1\n"
// exit = 0
//
// `v[0].v.len()`: rustc projects the index in place, borrows the field and reads its
// length, so the element is never copied. This build has no indexed place — a
// projection chain names a field by index, an index is a runtime value — so the
// element would have to be copied out of the vector to reach its field, which is the
// double free `vec_index_move_error` refuses. The refusal says which limit it is
// rather than borrowing `E0507`, because rustc accepts this program: the verdict and
// the code would disagree.
//
// Master refused this program too, but from a different site and with a different
// sentence (`len` on a `Vec` that is not a place), so it was never a double free
// there. This row pins the refusal *this* build gives: without the indexed-place
// arm the case falls back to that older sentence and the row's phrase fails.
// ---
struct Bag {
    v: Vec<u8>,
}

fn main() {
    let mut v: Vec<Bag> = Vec::new();
    v.push(Bag { v: vec![1u8; 3] });
    println!("{} {}", v[0].v.len(), v[0].v[0]);
}
