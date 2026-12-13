// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// `v[0] = S { … }` where `S` holds a `String`. The shape is older than the
// field-release: a struct holding a `Vec` double-freed here on master already
// (valgrind `Invalid free()`, rc 134), so this row was a refusal while the write
// copied the value into the slot and the temporary that built it still owned the
// same text — both released it, and the field-release this unit adds made that
// reachable for a `String` field too.
//
// The index write lowers as a move now (BUST-273's cut), so this is rustc's
// program: the old element is released, the value lands in the slot once, and a
// valgrind run of it reads 5 allocs / 5 frees with nothing lost. It stays here as
// the control for the walls beside it — `element_owns_buffer_read_refused` is
// still one, and this is the index shape that stopped being one.

struct S {
    name: String,
}

fn main() {
    let mut v: Vec<S> = Vec::new();
    v.push(S { name: String::from("first") });
    v[0] = S { name: String::from("second") };
    println!("{}", v.len());
}
