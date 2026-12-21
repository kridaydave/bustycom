// kind = "pass"
// stdout = "elem 5\n"
// exit = 0
// ---
// `println!("{} {}", v[0].name, v[0].n)`: the formatting argument is a field of an
// indexed element, and the field is read where the element lies rather than copied
// out of it.
//
// This was a `BUSTY002` refusal, and a load-bearing one: measured on an accepting
// build (the guard disabled and nothing else changed) the program printed `elem 5`
// and then exited 134 with `free(): double free detected in tcache 2`, valgrind
// naming the invalid free in the element's glue of a 4-byte block `main` had already
// freed — the formatter's copy released the text the vector's element still owned.
// The guard refused this spelling and *admitted the same read one field deeper*
// (`v[0].i.name`), which crashed the same way: a guard that stops at the first level
// admits the worse case and refuses the shallower one.
//
// The lift is the place walk the guard's comment asked for: the lowering walks the
// place from the element's address down through every field (`busty-mir`'s
// `read_place`), so the formatter reads the words where they lie for any depth, and
// the checker treats a field read below an index as a borrow of the element rather
// than a move out of a temporary.
//
// A binding that takes a field by value is still rustc's `E0507`
// (`expr/field_read_of_index_move_error`), and the deeper reads are
// `items/element_owns_buffer_deep_field_read`.

struct S {
    name: String,
    n: i64,
}

fn main() {
    let mut v: Vec<S> = Vec::new();
    v.push(S { name: String::from("elem"), n: 5 });
    println!("{} {}", v[0].name, v[0].n);
}
