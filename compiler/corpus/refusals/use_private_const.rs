// A private constant imported into another module: rustc's E0603 names the
// constant. The value is never read, so the import is the only error.

mod tables {
    const ASCII_START: u8 = 7;
}

use crate::tables::ASCII_START;

fn main() {
    println!("{}", ASCII_START);
}
