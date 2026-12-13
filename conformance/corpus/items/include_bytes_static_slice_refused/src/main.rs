// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A `static` whose initialiser is `include_bytes!`: the bytes live in read-only
// data with one address for the whole process, the same shape a plain `b"a\0b"`
// initialiser takes, so the static publishes the length of the blob it names.
// Promoted from `refuse` when the read-only array landed; the `const` case beside
// it pins the array-typed form of the same storage.
// ---
static BLOB: &[u8] = include_bytes!("../docs/blob.rs");

fn main() {
    println!("{}", BLOB.len());
}
