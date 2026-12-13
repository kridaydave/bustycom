// kind = "refuse"
// code = "BUSTY002"
// phrase = "an impl's trait argument cannot be `?Sized` in this build"
// stdout = "1\n"
// exit = 0
//
// The same wall reached from the other side. An `impl core::borrow::Borrow<u64> for
// S` is refused by the header rather than by an import, and it used to repeat the
// same module-only sentence — so this row is what says the cause reaches *every*
// site that refuses the name, not only the import one.
//
// `phrase` pins the clause the same way its sibling does
// (`crate/core_borrow_borrow_cause.rs`, the import form). The source here names
// `Borrow` only in the `impl` header: a `use` would stop at the import and this
// row would be testing the other case's site. rustc compiles it and prints `1`.
// ---
struct S {
    n: u64,
}

impl core::borrow::Borrow<u64> for S {
    fn borrow(&self) -> &u64 {
        &self.n
    }
}

fn main() {
    println!("{}", S { n: 1 }.n);
}
