// kind = "error"
// code = "E0507"
//
// The same refusal in the `match` spelling: the scrutinee is a reference to a
// value that owns a `String`, and `&x` would copy the pointee out of the borrow.
// rustc answers `E0507` at the pattern, and so does this. A `match` scrutinee is
// walked before its arms see it, so the pointee type here arrives without its
// `&` — reading it as "not a reference" answered `E0308` for a program rustc
// rejects on ownership.
// ---
struct P {
    a: u8,
    b: String,
}

fn main() {
    let p = P { a: 1, b: String::from("x") };
    let r = &p;
    match r { &x => println!("{}", x.a), }
}
