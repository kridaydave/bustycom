// kind = "pass"
// stdout = "Boom / boom\n"
// exit = 0
// ---
// `Debug::fmt(&self.0, f)` where `self.0: Box<dyn Error + Send + Sync>`: rustc
// answers it with the blanket `impl Debug for Box<T>`, forwarding to the pointee,
// whose own `fmt` is a slot in the object's table.
//
// `anyhow`'s `BoxedError` writes exactly this at `src/wrapper.rs:63` of 1.0.105,
// and the `Display` line beside it is the same call with `Display::fmt` — the two
// `fmt` rows the object's table carries are told apart by the trait the call names,
// which is what makes this print `Boom` and `boom` and not `Boom` twice.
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

struct Boxed(Box<dyn StdError + Send + Sync>);
impl Debug for Boxed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        Debug::fmt(&self.0, f)
    }
}
impl Display for Boxed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

fn main() {
    let boxed = Boxed(Box::new(Boom));
    println!("{:?} / {}", boxed, boxed);
}
