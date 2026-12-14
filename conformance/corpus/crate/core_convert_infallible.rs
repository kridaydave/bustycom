// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `core::convert::Infallible` is the type with no values, which an impl names to
// say a conversion cannot fail. `anyhow` is the crate that demands it:
// `src/context.rs` writes `use core::convert::Infallible;` and
// `impl<T> Context<T, Infallible> for Option<T>`, so the import is the wall and
// the type is named, never built.
//
// The case writes the same shape — a trait implemented for the empty type beside
// one implemented for a real type — and calls it through the bound. The empty
// type's arm can never run, which is what an empty enum means; the import and the
// impl are the whole of what this build owes until a crate reads a trait of it
// (`Display`, `Debug`, `Error`), and nothing in the tree does.
// ---
use core::convert::Infallible;

trait Fallible {
    fn code(&self) -> u8;
}

impl Fallible for Infallible {
    fn code(&self) -> u8 {
        0u8
    }
}

impl Fallible for u8 {
    fn code(&self) -> u8 {
        *self
    }
}

fn report<T: Fallible>(value: &T) -> u8 {
    value.code()
}

fn main() {
    println!("{}", report(&7u8));
}
