// kind = "pass"
// stdout = "true 7\n"
// exit = 0
//
// A module-qualified generic function item passed where a type parameter is bounded
// by a trait whose blanket impl asks for `F: FnOnce(..) -> T` (`syn`'s `Peek` with
// `Token![#]` -> `token::Pound`) is instantiated from that bound. And a function
// item handed to a parameter `fn() -> Result<T, ()>` settles the open return type
// from its own signature (`input.call(single_parse_outer)`).
// ---
mod tokens {
    pub struct Marker;
    pub struct Pound;
    impl From<Marker> for Pound {
        fn from(_: Marker) -> Pound { Pound }
    }
    pub fn make<S: Into<Pound>>(_s: S) -> Pound { Pound }
}

use tokens::{Marker, Pound};

trait Token {}
impl Token for Pound {}

trait Peek {}
impl<F: Copy + FnOnce(Marker) -> T, T: Token> Peek for F {}

fn check<T: Peek>(_token: T) -> bool { true }

fn parse<T>(f: fn() -> Result<T, ()>) -> T { f().unwrap() }
fn value() -> Result<u32, ()> { Ok(7) }

fn main() {
    println!("{} {}", check(tokens::make), parse(value));
}
