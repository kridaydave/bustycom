// kind = "pass"
// stdout = "4 0 255 42 128\n4 0 0 127\n"
// exit = 0
//
// The bytes a `CString`-shaped table cannot carry: an interior NUL, `0xff`, and
// `0x80`. A `const` is folded at its read and a `static` is materialised where it
// is read, and both are the literal's bytes exactly.
// ---
const C: &[u8] = b"\x00\xff\x2a\x80";
static S: &[u8] = b"\x00\0z\x7f";

fn main() {
    println!("{} {} {} {} {}", C.len(), C[0], C[1], C[2], C[3]);
    println!("{} {} {} {}", S.len(), S[0], S[1], S[3]);
}
