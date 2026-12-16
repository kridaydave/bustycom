// kind = "pass"
// stdout = "xy\n2 xy\nxy\nSome(\"xy\") true\n"
// exit = 0
//
// TLDR: a formatting argument reads the field it names, so a field that owns a
// buffer can be printed and then asked about again.
//
// `println!` borrows its arguments for the call, and that is a read of the place
// the argument names rather than a move out of it. The first block prints `h.text`
// twice — once alone, once beside its own length — and the second does the same
// to an `Option` field after a `Some(ref v)` match, where the match has already
// read `h.opt` once: the read after a read is what a move refuses, and `E0382 use
// of moved value: h.text` was this build's answer to both before the read context
// reached the field at all.
// ---
struct Held {
    text: String,
    opt: Option<String>,
}

fn main() {
    let h = Held { text: String::from("xy"), opt: Some(String::from("xy")) };
    println!("{}", h.text);
    println!("{} {}", h.text.len(), h.text);
    match h.opt {
        Some(ref v) => println!("{}", v),
        None => println!("none"),
    }
    println!("{:?} {}", h.opt, h.opt.is_some());
}
