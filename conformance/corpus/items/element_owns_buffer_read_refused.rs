// kind = "refuse"
// code = "BUSTY002"
// phrase = "a field read through an index of `Vec<S>`, whose element owns a buffer"
// stdout = "elem 5\n"
// exit = 0
// ---
// `println!("{} {}", v[0].name, v[0].n)`: the formatting argument *is* the field
// read, and a formatting argument copies the value it prints into a temporary the
// statement releases. A field of an element that owns a buffer is not this build's
// to copy — the copy released the text the vector's element still owned, and the
// second release was `free(): double free detected in tcache 2` (rc 134).
//
// The other spellings of the same read are rustc's programs now: a receiver
// (`v[0].name.len()`), an index base (`v[0].v[0]`) and a `Copy` field read the field
// where the element lies (`index_place_of_owning_element_refused`), and a binding
// that takes the field by value is rustc's `E0507` (`field_read_of_index_move_error`).
// What is left here is the one spelling with no path to a formatter that does not
// copy: rustc prints it, this build refuses it by name.
//
// The refusal is load-bearing, measured on an accepting build (the guard disabled and
// nothing else changed): this program prints `elem 5` and then exits 134 with
// `free(): double free detected in tcache 2`, valgrind naming the invalid free in the
// element's glue of a block `main` had already freed. Lifting it needs a formatter
// path that reads the field where it lies, not a wider guard.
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
