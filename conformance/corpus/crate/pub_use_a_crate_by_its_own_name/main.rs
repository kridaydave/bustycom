// kind = "pass"
// stdout = "7\n11\n12\n"
// exit = 0
// notes = "`syn` writes `pub use quote;` inside its `pub mod __private`, and this case pins the shape: the re-export names the whole `quote` crate, so a dependent that was handed `mid` alone (never `quote`) reaches `mid::__private::quote::seven` and its nested module, and the crate's own copy of the path reaches the same one. The three lines are the crate function, its nested module, and `mid`'s own call through the re-export"
//
// The re-exported name is a *crate*, not a module of `mid`'s: the archive that
// `mid` was linked against is the one the dependent's call runs, which is what the
// third line proves — `mid`'s own `__private::quote::nested::eleven` and the
// dependent's `mid::__private::quote::nested::eleven` answer one function.
// ---
fn main() {
    println!("{}", mid::__private::quote::seven());
    println!("{}", mid::__private::quote::nested::eleven());
    println!("{}", mid::through_export());
}
