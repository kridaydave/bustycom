// kind = "pass"
// stdout = "boom\n"
// exit = 0
//
// `Display::fmt(&self.0, f)` with `self.0: Box<dyn Error + Send + Sync>` — the line
// anyhow's `impl Display for BoxedError` writes (`src/wrapper.rs:70`), one step
// past the `Debug` half.
//
// The two halves are separate cases because they are separate slots: a `dyn Error`
// carries `Debug::fmt` and `Display::fmt` in one table, so a dispatch chosen by the
// method's *name* prints whichever supertrait the table lists first. `Boom`'s two
// renderings differ (`Boom` against `boom`), so this line is the evidence that the
// written trait picked the slot.
// ---
use std::error::Error;
use std::fmt;

#[derive(Debug)]
struct Boom;

impl fmt::Display for Boom {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "boom")
    }
}

impl Error for Boom {}

struct BoxedError(Box<dyn Error + Send + Sync>);

impl fmt::Display for BoxedError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

fn main() {
    let w = BoxedError(Box::new(Boom));
    println!("{}", w);
}
