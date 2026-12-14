// kind = "pass"
// stdout = "[92, 120, 102, 102] 4\n[92, 120, 102, 102, 92, 34] 6\n"
// exit = 0
//
// A raw byte string has no escapes at all: `br"\xff"` is the four bytes `\`, `x`,
// `f`, `f` and `br#"\xff\""#` is six. This is the direction the escape fix must
// not move — a decoder that treated the text before a quote as escaped would turn
// these into 0xff and a quote, so the raw form is pinned against the same literal
// kind the escaped form is read for.
// ---
fn main() {
    let raw: &[u8] = br"\xff";
    println!("{:?} {}", raw, raw.len());
    let hashed: &[u8] = br#"\xff\""#;
    println!("{:?} {}", hashed, hashed.len());
}
