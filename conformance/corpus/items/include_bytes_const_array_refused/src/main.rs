// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// The array-typed form of the case beside it: a `const` whose initialiser is
// `include_bytes!` is the read-only array the byte-string unit emits, so the bytes
// outlive every frame and the length is read from storage rather than from a value
// built in the compiled body. Promoted from `refuse` when that array landed — the
// `static` and `const` forms agree only once both take one address per process.
// ---
const BLOB: &[u8; 3] = include_bytes!("../docs/blob.rs");

fn main() {
    println!("{}", BLOB.len());
}
