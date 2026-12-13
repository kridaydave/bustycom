// kind = "refuse"
// code = "BUSTY002"
// phrase = "a comparison of slices whose element is wider than a byte"
// stdout = "false\n"
// exit = 0
//
// `char` is four bytes and is a byte-comparable element only in the sense that a code
// point is its bytes: `'a'` is `61 00 00 00` and `'\u{161}'` is `61 01 00 00`, so a
// one-byte walk called the two equal where rustc says `false`. It proves the width
// rule is about `size_of`, not about the element being an integer.
// ---
fn main() {
    let g = ['a'];
    let h = ['\u{161}'];
    println!("{}", &g[..] == &h[..]);
}
