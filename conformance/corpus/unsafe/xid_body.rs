// kind = "pass"
// stdout = "1\n0\n0\n0\n0\n"
// exit = 0
// ---
// unicode-ident's `is_xid_start` body, character for character, with `u32` where
// the crate takes a `char`: the trie lookup through `get` and `unwrap_or`, the
// arithmetic that computes the leaf offset, and the unchecked read of the leaf
// byte whose bit is the answer. This is the shape the crate's two public functions
// are, so the surface it needs is what this case measures.
fn xid_start(ch: u32, trie: &[u8], leaf: &[u8]) -> bool {
    if ch < 128 {
        return ch == 65;
    }
    let chunk = *trie.get(ch as usize / 8 / 64).unwrap_or(&0);
    let offset = chunk as usize * 64 / 2 + ch as usize / 8 % 64;
    unsafe { leaf.get_unchecked(offset) }.wrapping_shr(ch % 8) & 1 != 0
}

fn main() {
    let trie = [3u8, 0];
    let mut leaf = [0u8; 256];
    leaf[0] = 1;
    let leaf_ref: &[u8] = &leaf;
    let trie_ref: &[u8] = &trie;
    println!("{}", if xid_start(65, trie_ref, leaf_ref) { 1 } else { 0 });
    println!("{}", if xid_start(66, trie_ref, leaf_ref) { 1 } else { 0 });
    println!("{}", if xid_start(67, trie_ref, leaf_ref) { 1 } else { 0 });
    println!("{}", if xid_start(1, trie_ref, leaf_ref) { 1 } else { 0 });
    println!("{}", if xid_start(0x100, trie_ref, leaf_ref) { 1 } else { 0 });
}
