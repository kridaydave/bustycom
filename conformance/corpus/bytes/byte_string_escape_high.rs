// kind = "pass"
// stdout = "255 10 2\n255 1\n[255, 254, 255] 3\n[0, 97, 98, 0] 4\n127 1 | 128 1\n"
// exit = 0
//
// A `\xNN` escape in a byte string is **one byte**, for every `NN` from 0x00 to 0xFF.
// This build read the same escape as the codepoint `U+00NN` and wrote its UTF-8,
// so `b"\xff"` was `C3 BF`: two bytes here, and `195 2` for a two-byte literal.
// Every binary literal a program writes this way — a protocol frame, a JPEG
// marker, a BOM — was silently corrupted, in a body, with no diagnostic. The rows
// are `0xff` before a newline, `0xff` alone (length one, not two), a run of three,
// an interior NUL, and the 0x7f/0x80 boundary pair, which is where a `str`'s
// 0x7F cap ends and a byte's range does not.
// ---
fn main() {
    let eof: &[u8] = b"\xff\n";
    println!("{} {} {}", eof[0], eof[1], eof.len());
    let one: &[u8] = b"\xff";
    println!("{} {}", one[0], one.len());
    let run: &[u8] = b"\xff\xfe\xff";
    println!("{:?} {}", run, run.len());
    let zero: &[u8] = b"\x00ab\x00";
    println!("{:?} {}", zero, zero.len());
    let low: &[u8] = b"\x7f";
    let high: &[u8] = b"\x80";
    println!("{} {} | {} {}", low[0], low.len(), high[0], high.len());
}
