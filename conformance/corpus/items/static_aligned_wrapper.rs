// kind = "pass"
// stdout = "18.0.0\n3 159 4\n"
// exit = 0
// ---
// unicode-ident's generated tables: a `#[repr(C, align(8))]` generic tuple struct
// around the array, a `static` of it holding a literal, a `pub const
// UNICODE_VERSION: (u8, u8, u8)` read by field, and the index arithmetic the
// lookup does on the way to a leaf — a byte chosen by `ch as usize / 8 / CHUNK`,
// scaled by `CHUNK / 2`, and bounded by a modulo. The alignment is why the
// wrapper exists: the generated table wants its array on an 8-byte boundary
// whatever the element type.
#[repr(C, align(8))]
pub(crate) struct Align8<T>(pub(crate) T);

pub const UNICODE_VERSION: (u8, u8, u8) = (18, 0, 0);

pub(crate) const CHUNK: usize = 64;
pub(crate) const LEAF_START: usize = 0;

pub(crate) static TRIE_START: Align8<[u8; 4]> = Align8([0x03, 0x05, 0x07, 0x09]);

fn main() {
    println!("{}.{}.{}", UNICODE_VERSION.0, UNICODE_VERSION.1, UNICODE_VERSION.2);
    let ch = 0x1ffusize;
    let chunk = TRIE_START.0[ch / 8 / CHUNK];
    let offset = LEAF_START + chunk as usize * CHUNK / 2 + ch / 8 % CHUNK;
    println!("{} {} {}", chunk, offset, TRIE_START.0.len());
}
