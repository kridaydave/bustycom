// kind = "error"
// code = "E0308"
//
// A well-formed constant in a well-formed const slot whose *type* is not the
// parameter's: `3` where `const B: bool` asks for a value. rustc's E0308 at the
// argument. Accepting it is the expensive class — the crate compiles at a layout
// rustc never produced — so the value is checked against the type the parameter
// declared, not only against the slot's kind.
// ---
struct Flag<const B: bool> {
    value: u8,
}

fn main() {
    let f: Flag<3> = Flag { value: 7 };
    println!("{}", f.value);
}
