// kind = "error"
// code = "E0438"
//
// A constant in an impl of a synthesised std trait: rustc's `const `WIDTH` is
// not a member of trait `From``. `From` declares `from` and no constant, and this
// is the builtin path's counterpart of `assoc_const_not_member`, whose trait the
// crate declares itself.
// ---
struct S;

impl From<u8> for S {
    fn from(value: u8) -> S {
        let _ = value;
        S
    }

    const WIDTH: usize = 8;
}

fn main() {
    let s = S::from(1u8);
    let _ = s;
    println!("{}", 1);
}
