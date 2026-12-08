// A `const` and a `static` reach another module through a `use`: a single name,
// a group, an alias, a `pub use` re-export through a third file, and a constant
// whose own initialiser reads one it imported. The reads also go through the
// qualified paths, so both ways of naming a value item are pinned.

mod reader;
mod tables;

use crate::reader::first_byte;
use crate::reader::LEAF as RE_EXPORTED;
use crate::reader::TRIPLE;
use crate::tables::ASCII_CONTINUE;
use crate::tables::{ASCII_START, CHUNK};
use crate::tables::LEAF as LEAF_ALIAS;

// An initialiser that reads a constant this module imported.
const AFTER_START: u8 = ASCII_START + 1;

fn main() {
    println!("{}", ASCII_START);
    println!("{}", ASCII_CONTINUE[2]);
    println!("{}", CHUNK);
    println!("{}", LEAF_ALIAS);
    println!("{}", RE_EXPORTED);
    println!("{}", AFTER_START);
    println!("{}", TRIPLE);
    println!("{}", first_byte(1));
    println!("{}", crate::reader::TRIPLE);
    println!("{}", tables::LEAF);
    println!("{}", crate::tables::ASCII_CONTINUE[0]);
    println!("{}", reader::first_byte(3));
}
