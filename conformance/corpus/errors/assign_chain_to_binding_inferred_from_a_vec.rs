// kind = "error"
// code = "E0308"
//
// The guard on `expr/assign_chain_to_inferred_binding.rs`, and the reason the
// lineage of the binding's type matters rather than whether the `let` wrote one: a
// binding initialised from a `vec![…]` holds a real `Vec`, so assigning a chain to it
// is rustc's `E0308` exactly as an annotated one is. Only a binding whose type is a
// chain's own materialisation is exempt, and this one is not.
//
// Removing that distinction accepted this program in silence — the widening that a
// relaxation must not introduce.
// ---
fn main() {
    let mut v = vec![String::from("a")];
    let a = ["x".to_string()];
    v = a.into_iter().map(|s| s);
    println!("{}", v.len());
}
