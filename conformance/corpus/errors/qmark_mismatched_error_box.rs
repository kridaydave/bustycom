// kind = "error"
// code = "E0277"
//
// The direction that must keep refusing: the same `?` in a body returning a box
// of a *different* object trait. `Outer` is an `Error` — so it converts into
// `Box<dyn Error>` — and rustc has no `From<Outer> for Box<dyn Debug>`, so the
// conversion the operator asks for does not exist and the program is refused
// with E0277 (`?` couldn't convert the error to `Box<dyn Debug>`).
//
// This is the case a `?` that accepted any trait object would fail: answering
// "the body's error type is a box, so box the operand" without asking which
// trait would build a table for `Debug` over `Outer` and run a program rustc
// rejects. The impl row is the whole answer, which is why the accept path reads
// `From` and not the shape of the two types.
//
// The boxed variant of this shape (`Box<dyn Error>` reached from a failed
// `std::parse`) accepts, and `items/qmark_box_dyn_error.rs` holds that half.
// ---
use std::error::Error;
use std::fmt;
use std::fmt::Debug;

#[derive(Debug)]
struct Outer;

impl fmt::Display for Outer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "outer")
    }
}

impl Error for Outer {}

fn inner() -> Result<i64, Outer> {
    Err(Outer)
}

fn main() -> Result<(), Box<dyn Debug>> {
    let n = inner()?;
    println!("{}", n);
    Ok(())
}
