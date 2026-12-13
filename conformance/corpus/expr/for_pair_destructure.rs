// kind = "pass"
// stdout = "294 3\n"
// exit = 0
//
// `for (i, b) in s.as_bytes().iter().enumerate()`: the chain's item is the pair
// `(usize, &u8)`, and the loop binds both names from one walk of the sequence —
// `i` by value, and `b` as the element `iter()` hands it, so `*b` reads the byte.
// This build carries the element by value, which is the same byte, and `*b` reads
// the value the binding holds.
//
// anstyle's `DisplayBuffer::write_str` writes exactly this loop, and it was the wall
// behind its coherence wall: `src/color.rs:580`, `BUSTY002`.
// ---
fn main() {
    let s = "abc";
    let mut sum = 0u32;
    let mut idx = 0usize;
    for (i, b) in s.as_bytes().iter().enumerate() {
        sum = sum + *b as u32;
        idx = idx + i;
    }
    println!("{} {}", sum, idx);
}
