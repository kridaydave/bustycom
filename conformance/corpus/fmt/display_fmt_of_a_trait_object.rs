// kind = "pass"
// stdout = "boom|Boom\n"
// exit = 0
// ---
// `Display::fmt` and `Debug::fmt` qualified on a `&(dyn Error + Send + Sync)`: two
// supertraits of the object's own trait, and both declare a method called `fmt`.
//
// The table `dyn Error` carries is flattened over its supertrait closure, so it
// holds two `fmt` rows; picking one by name alone takes whichever sits first, which
// is `Debug`'s, and printed `Boom|Boom`. The trait the call names is the row rustc
// calls.
use std::error::Error as StdError;
use std::fmt::{self, Debug, Display};

struct Boom;
impl Display for Boom {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "boom")
    }
}
impl Debug for Boom {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Boom")
    }
}
impl StdError for Boom {}

fn show(e: &(dyn StdError + Send + Sync)) -> String {
    format!("{}|{:?}", e, e)
}

fn main() {
    println!("{}", show(&Boom));
}
