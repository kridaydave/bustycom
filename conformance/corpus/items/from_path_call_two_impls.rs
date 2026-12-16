// kind = "pass"
// stdout = "A B\n"
// exit = 0
//
// The associated-function spelling of the same two impls: `E::from(x)` is resolved
// by the argument's type, not by the first `from` row the enum declares. The `?`
// half lives in `items/qmark_two_from_impls_one_body.rs`; this row pins that the
// path call selects the same pair.
// ---
struct Int;
struct Float;

enum E {
    A(Int),
    B(Float),
}

impl From<Int> for E {
    fn from(_e: Int) -> E {
        E::A(Int)
    }
}

impl From<Float> for E {
    fn from(_e: Float) -> E {
        E::B(Float)
    }
}

fn main() {
    let a = E::from(Int);
    let b = E::from(Float);
    match a {
        E::A(_) => print!("A"),
        E::B(_) => print!("B"),
    }
    match b {
        E::A(_) => print!(" A\n"),
        E::B(_) => print!(" B\n"),
    }
}
