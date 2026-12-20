// kind = "error"
// code = "E0507"
// rustc_codes = ["E0507"]
//
// `let v = g.items[0].args;` — the element is borrowed (the index is the base of a
// field read, so it reads where the vector holds it), and the *field* is then asked
// for by value. The element owns the `Vec<String>` and the binding is this
// statement's owner, so rustc refuses the move and names the sequence it was made
// out of: E0507 "cannot move out of index of `Vec<Item>`". This build's sentence is
// rustc's, against the sequence the index reads rather than against the reference
// the index made for itself.
//
// The borrow spelling of the same read — `g.items[0].args.len()` — is
// `index_place_of_owning_element_refused`, which is rustc's program now.
// ---
struct Item {
    args: Vec<String>,
}

struct G {
    items: Vec<Item>,
}

fn main() {
    let g = G { items: vec![Item { args: vec!["a".to_string()] }] };
    let v = g.items[0].args;
    println!("{}", v.len());
}
