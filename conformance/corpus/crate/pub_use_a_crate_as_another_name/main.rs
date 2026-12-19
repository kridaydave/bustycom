// kind = "pass"
// stdout = "7\n"
// exit = 0
// notes = "`pub use quote as q;` binds the crate under the alias, so the path a dependent writes is `mid::printer::seven` and the item behind it is `quote`'s. The alias is not the crate's name — `mid::quote` names nothing — so this pins that the binding is by the name the `use` wrote"
//
// `syn`'s `export` module writes the same shape with the crate's own name beside
// this one; the rename is the half that a binding by the *crate's* name would get
// wrong, and the call below is what a wrong binding fails.
// ---
fn main() {
    println!("{}", mid::printer::seven());
}
