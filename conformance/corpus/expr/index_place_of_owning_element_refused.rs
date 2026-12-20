// kind = "pass"
// stdout = "3 1\n"
// exit = 0
// ---
// `v[0].v.len()`: rustc projects the index in place, borrows the field out of the
// element's own storage and reads its length, so the element is never copied. This
// build has no indexed place projection, so it used to refuse the program by name —
// an element that owns a buffer had to be copied out of the vector to reach its
// field, which is the double free `vec_index_move_error` refuses.
//
// The index now borrows the element (`IndexRef`) whenever it is the base of a field
// read, and the field read walks that borrow, so the field is read where the element
// lies: this is rustc's program and rustc's bytes. The second half of the row is the
// neighbour that stayed: `v[0].v[0]` reads a `u8` through the same field, and a
// field read that is a *value* use is still `E0507` (`field_read_of_index_move_error`).
struct Bag {
    v: Vec<u8>,
}

fn main() {
    let mut v: Vec<Bag> = Vec::new();
    v.push(Bag { v: vec![1u8; 3] });
    println!("{} {}", v[0].v.len(), v[0].v[0]);
}
