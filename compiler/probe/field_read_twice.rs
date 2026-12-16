// A formatting argument is a read of the field, not a move of it: `println!`
// borrows its arguments for the call, so a field that owns a buffer can be
// printed and then asked about again. Both halves matter — the read after the
// first is what a move would refuse.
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
