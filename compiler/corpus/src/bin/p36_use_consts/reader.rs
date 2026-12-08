// A module that reads the tables through its own imports and hands one of them
// on: an aliased import folded into a constant, a grouped import read by a
// function, and a `pub use` that re-exports a constant it never declares.

use crate::tables::LEAF as TABLE_LEAF;
use crate::tables::{ASCII_CONTINUE, ASCII_START};

pub use crate::tables::LEAF;

pub const TRIPLE: u16 = TABLE_LEAF * 3;

pub fn first_byte(index: usize) -> u8 {
    ASCII_CONTINUE[index] + ASCII_START
}
