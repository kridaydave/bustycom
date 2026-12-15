// kind = "pass"
// stdout = "kept 30 50\n"
// exit = 0
//
// A base that is a place gives up only the fields the literal does not write: the
// `String` moves out of `s` and the binding keeps the rest of its fields, which
// is rustc's partial move. The base's own glue must not release the buffer the
// new value now owns — a second `free` on the same text aborts here.
// ---
struct S {
    text: String,
    b: u8,
    c: u8,
}

fn main() {
    let s = S {
        text: String::from("kept"),
        b: 30,
        c: 40,
    };
    let t = S { c: 50, ..s };
    println!("{} {} {}", t.text, s.b, t.c);
}
