// kind = "error"
// code = "E0046"
//
// A trait a dependency declares requires `const FLAGS`: an `impl` here that leaves
// it out has not implemented the trait. rustc answers `E0046`, naming the missing
// item (`bitflags::Flags::FLAGS` is the shape whose whole contract is the constant).
//
// The `trait` record carried the methods it requires and the subset it provides,
// and no associated constants at all, so an `impl` missing one was accepted here and
// ran — the one member of a trait the image had no way to state.
// ---
struct S;

impl helper::Flags for S {
    fn bits(&self) -> u64 {
        1
    }
}

fn main() {
    println!("{}", helper::Flags::bits(&S));
}
