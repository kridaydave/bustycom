// kind = "pass"
// stdout = "deep\n"
// exit = 0
// ---
// The read one field below the spelling `items/element_owns_buffer_read_refused`
// used to refuse: `v[0].i.name` in a formatting argument. The guard that refused
// the shallower read did not see this one, and this build printed `deep` and then
// aborted with `free(): double free detected in tcache 2` (rc 134) — valgrind named
// the invalid free in the element's glue of a 4-byte block `main` had already freed.
//
// The place walk is what lifts it: the formatter reads `name` where the element
// holds it, so nothing is copied and nothing is released twice. `rustc` prints the
// same bytes and exits 0.

struct In {
    name: String,
}

struct Out {
    i: In,
}

fn main() {
    let v: Vec<Out> = vec![Out { i: In { name: String::from("deep") } }];
    println!("{}", v[0].i.name);
}
