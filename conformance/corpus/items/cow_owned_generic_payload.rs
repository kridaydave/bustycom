// kind = "pass"
// stdout = "owned\n"
// exit = 0
// ---
//
// `Cow<'static, T>` for a crate's own `Clone` type: the owned payload is the
// type's own `<T as ToOwned>::Owned`. clap_builder's `Cow<'_, StyledStr>` is
// this shape.
use std::borrow::Cow;

#[derive(Clone)]
struct T;

fn owned() -> Cow<'static, T> {
    Cow::Owned(T)
}

fn main() {
    let c = owned();
    if let Cow::Owned(_) = c {
        println!("owned");
    }
}
