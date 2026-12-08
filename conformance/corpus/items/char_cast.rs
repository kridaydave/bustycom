// kind = "pass"
// stdout = "65 122 65\n"
// exit = 0
//
// A `char` is a `u32` with its own type: rustc casts it to any integer, truncating
// into a narrower one and zero-extending into a wider one. This is the shape a trie
// lookup writes (`ASCII_START.0[ch as usize]`), which is what made `ch as usize` in
// unicode-ident the last thing that crate could not compile.
// ---
fn main() {
    let ch = 'A';
    let wide = ch as usize;
    let narrow = 'z' as u8;
    let same = ch as u32;
    println!("{} {} {}", wide, narrow, same);
}
