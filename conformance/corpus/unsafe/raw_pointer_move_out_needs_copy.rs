// kind = "error"
// code = "E0507"
// ---
// `*p` on a raw pointer is a move, and a value without `Copy` cannot be moved
// out of an address: there is no place to leave empty behind it.
struct Slot {
    text: String,
}

fn main() {
    let s = Slot { text: String::from("hi") };
    let p: *const Slot = &s;
    let v = unsafe { *p };
    println!("{}", v.text.len());
}
