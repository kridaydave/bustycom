// The tables another module imports: the shape `unicode-ident` keeps its
// character classes in — crate-visible constants and one static.

pub(crate) const ASCII_START: u8 = 7;
pub(crate) const ASCII_CONTINUE: [u8; 4] = [0, 1, 2, 3];
pub(crate) static CHUNK: u8 = 40;
pub const LEAF: u16 = 512;
