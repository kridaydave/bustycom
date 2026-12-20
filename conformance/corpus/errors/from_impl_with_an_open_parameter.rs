// kind = "error"
// code = "E0277"
//
// `S::from(t)` where `t` is the body's own open parameter and every impl of the
// conversion **names** the type it converts from: no impl answers for every `T`,
// so the body needs `S: From<T>` and rustc refuses the definition. This build
// accepted it — an unsettled argument fell to the impl the argument could be
// made to fit, which is a wrong acceptance rather than a wall, so nothing in the
// corpus could see it.
//
// The pass case beside this one carries the boundary: a `where S: From<T>`
// clause promises the conversion for every `T` and stays accepted, and so does a
// blanket `impl<T> From<T>`. rustc's sentence, its code and its column.
// ---
struct S;

impl From<u8> for S {
    fn from(_: u8) -> S {
        S
    }
}
impl From<u16> for S {
    fn from(_: u16) -> S {
        S
    }
}

fn pick<T>(t: T) -> S {
    S::from(t)
}

fn main() {
    pick(1u8);
}
