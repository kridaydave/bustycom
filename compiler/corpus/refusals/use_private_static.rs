// A private static imported into another module: rustc's E0603 names the static,
// not a "constant", so the noun is pinned by the import of one.

mod tables {
    static CHUNK: u8 = 40;
}

use crate::tables::CHUNK;

fn main() {
    println!("{}", CHUNK);
}
