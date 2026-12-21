// kind = "error"
// code = "E0507"
// rustc_codes = ["E0507"]
//
// The two-level spelling of the move `expr/field_read_of_index_move_error` pins
// against the one-level read: `let s: String = v[0].i.name;` takes a field by value
// out of an element of a vector, and the element's storage is not this statement's
// to empty. rustc refuses it E0507 "cannot move out of index of `Vec<Out>`" and this
// build's sentence is the same, against the sequence the index reads.
//
// A *read* of the same field is rustc's program
// (`items/element_owns_buffer_deep_field_read`): the difference is the binding, not
// the depth.
// ---
struct In {
    name: String,
}

struct Out {
    i: In,
}

fn main() {
    let v: Vec<Out> = vec![Out { i: In { name: String::from("deep") } }];
    let s: String = v[0].i.name;
    println!("{}", s);
}
