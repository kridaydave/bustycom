// kind = "pass"
// stdout = "10 11 12 13\n0\n"
// exit = 0
//
// An integer literal's width is decided by its uses, not by a shift that reads it
// first: the count of a shift is any integer width, and the shift's own width is
// the position's. `idx` here is an array index, so it is a `usize` even though a
// `idx >> 1` was read before the index was; that program refused with
// `E0308 expected usize, found i32`, which is `zmij`'s
// `ExpFloatShuffleTable::new` (`idx >> 2`, then `data[out + i]`).
// ---
fn main() {
    let mut d = [0u8; 8];
    let mut idx = 0;
    let _folded = idx >> 1;
    while idx < 4 {
        d[idx * 2] = 10 + idx as u8;
        idx += 1;
    }
    println!("{} {} {} {}", d[0], d[2], d[4], d[6]);
    let count = 0;
    let _ = 1u16 << count;
    let width: u16 = count;
    println!("{}", width);
}
