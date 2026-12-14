// kind = "pass"
// stdout = "true\nfalse\nfalse\n"
// exit = 0
// ---
// unicode-ident's `is_xid_start` with the crate's own `char` parameter: the ASCII
// fast path first, then the trie byte (`get(...).unwrap_or(&TRIE[ZERO])`), the
// leaf offset (`ch as usize / 8 / CHUNK`, `ch as usize / 8 % CHUNK`), and the bit
// `wrapping_shr(ch as u32 % 8) & 1` reads out of the leaf with `get_unchecked`.
// Every cast the crate makes is `char` to `usize` or `u32`, not the `u32`
// stand-in `conformance/corpus/unsafe/xid_body.rs` measures.
const CHUNK: usize = 64;
const LEAF_START: usize = 0;
const ZERO_START: usize = 1;
const TRIE_START: [u8; 2] = [0x03, 0x00];
const LEAF: [u8; 256] = [0u8; 256];

fn is_xid_start(ch: char) -> bool {
    if ch.is_ascii() {
        return ch == 'a' || ch == 'A';
    }
    let chunk = *TRIE_START.get(ch as usize / 8 / CHUNK).unwrap_or(&TRIE_START[ZERO_START]);
    let offset = LEAF_START + chunk as usize * CHUNK / 2 + ch as usize / 8 % CHUNK;
    unsafe { LEAF.get_unchecked(offset) }.wrapping_shr(ch as u32 % 8) & 1 != 0
}

fn main() {
    println!("{}", is_xid_start('a'));
    println!("{}", is_xid_start('é'));
    println!("{}", is_xid_start('\u{1000}'));
}
