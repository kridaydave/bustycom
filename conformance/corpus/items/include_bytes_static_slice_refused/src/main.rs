// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A `static` whose initialiser is `include_bytes!` needs the bytes in read-only
// data with one address for the process, and this build now names that storage
// for the slice form, so the row is what rustc prints. Like the array-typed case
// beside it this promotion is inherited staleness rather than this change's: trunk
// `c63b9610` already compiled both, which is what the `--gate` said.
// ---
static BLOB: &[u8] = include_bytes!("../docs/blob.rs");

fn main() {
    println!("{}", BLOB.len());
}
