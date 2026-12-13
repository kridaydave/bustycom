// kind = "refuse"
// code = "BUSTY002"
// phrase = "a field read through an index of `Vec<S>`, whose element owns a buffer"
// stdout = "elem 5\n"
// exit = 0
// ---
// `v[0].name` and `v[0].n`: the element is read as a value, and an element that
// holds a `String` is a copy of a buffer this build cannot move out of the vector.
// The sentence and the refusal are master's, which applied them to an element with
// a `Drop` impl of its own; the element that holds a buffer joins it now that its
// release runs, because the copy's drop and the vector's release free the same
// text (`free(): double free detected in tcache 2`, rc 134, against master's leak).
//
// A vector of such an element is still usable through `len`, `push` and a
// by-value `for`, which is what `struct_field_owns_buffer_drop` exercises.

struct S {
    name: String,
    n: i64,
}

fn main() {
    let mut v: Vec<S> = Vec::new();
    v.push(S { name: String::from("elem"), n: 5 });
    println!("{} {}", v[0].name, v[0].n);
}
