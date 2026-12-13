// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// The array-typed form of the case beside it: a `const` holding bytes needs
// storage that outlives every frame, and this build now names that storage, so
// the row is what rustc prints — the length of the three bytes. The refusal this
// case used to be was inherited staleness, measured on trunk `c63b9610` before
// the vector-temporary change that carries this promotion: the row is promoted
// here because a `--gate` reads master's case list against the branch's compiler.
// ---
const BLOB: &[u8; 3] = include_bytes!("../docs/blob.rs");

fn main() {
    println!("{}", BLOB.len());
}
