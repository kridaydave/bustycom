// kind = "pass"
// stdout = "24 5 2 8 10 4 4 8 5 6 15\ntrue false true\ntrue true true\nfalse false true true\ntrue false true\ntrue\n"
// exit = 0
//
// rustc's ASCII classes over a **byte**: the eleven `u8` predicates `csv` and
// every lexer write, and the one class the slice has. The counts are a table
// rather than a spot check — the same 24 bytes are asked of every predicate, so a
// class wired to the wrong range moves one column and leaves the others alone.
//
// The negatives are the ones a Unicode reading gets wrong: `\x0b` is not ASCII
// whitespace (`\t`, `\n`, `\x0c`, `\r` and space are, and nothing else),
// `\xa0` is whitespace to Unicode and not ASCII, and `is_ascii_digit` answers
// only for `0`..=`9`. The slice's `is_ascii` is `true` for the empty slice — there
// is no byte that fails — and `false` for the first byte at or past 0x80.
//
// `b"09".is_ascii_digit()` is `E0599` in rustc too: the rest of the family is the
// byte's alone, so nothing here asks a slice for it.
// ---
fn one(x: bool) -> u32 { if x { 1 } else { 0 } }

fn main() {
    let bytes: [u8; 24] = [0, 9, 10, 11, 12, 13, 31, 32, 33, 47, 48, 57, 58, 64, 65, 70, 71, 90, 95, 97, 102, 103, 122, 127];
    let mut ascii = 0u32; let mut wsa = 0u32; let mut dig = 0u32; let mut alpha = 0u32;
    let mut aln = 0u32; let mut low = 0u32; let mut upp = 0u32; let mut ctla = 0u32;
    let mut punc = 0u32; let mut hex = 0u32; let mut graph = 0u32;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        ascii += one(b.is_ascii());
        wsa += one(b.is_ascii_whitespace());
        dig += one(b.is_ascii_digit());
        alpha += one(b.is_ascii_alphabetic());
        aln += one(b.is_ascii_alphanumeric());
        low += one(b.is_ascii_lowercase());
        upp += one(b.is_ascii_uppercase());
        ctla += one(b.is_ascii_control());
        punc += one(b.is_ascii_punctuation());
        hex += one(b.is_ascii_hexdigit());
        graph += one(b.is_ascii_graphic());
        i += 1;
    }
    println!("{} {} {} {} {} {} {} {} {} {} {}", ascii, wsa, dig, alpha, aln, low, upp, ctla, punc, hex, graph);

    println!("{} {} {}", b"a1".is_ascii(), b"a\x80".is_ascii(), b"".is_ascii());
    let empty: &[u8] = &[];
    let cut: &[u8] = &bytes[..2];
    println!("{} {} {}", empty.is_ascii(), cut.is_ascii(), bytes[..3].is_ascii());

    println!("{} {} {} {}", b'\x0b'.is_ascii_whitespace(), b'\xa0'.is_ascii_whitespace(), b' '.is_ascii_whitespace(), b'\x0c'.is_ascii_whitespace());
    println!("{} {} {}", b'0'.is_ascii_digit(), b'a'.is_ascii_digit(), b'f'.is_ascii_hexdigit());
    println!("{:?}", b'f'.is_ascii());
}
