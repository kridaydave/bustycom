// kind = "error"
// code = "E0437"
//
// A `type` binding in an impl of a synthesised std trait: rustc's `type `Width`
// is not a member of trait `From``. `From` binds no associated type, and this is
// the builtin path's counterpart of `assoc_type_extra_binding`, whose trait the
// crate declares itself.
// ---
struct S;

impl From<u8> for S {
    fn from(value: u8) -> S {
        let _ = value;
        S
    }

    type Width = usize;
}

fn main() {
    let s = S::from(1u8);
    let _ = s;
    println!("{}", 1);
}
