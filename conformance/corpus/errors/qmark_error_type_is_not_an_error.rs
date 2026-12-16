// kind = "error"
// code = "E0277"
//
// The half that must keep answering E0277: the body returns `Box<dyn Error>`,
// the floor does carry `From<E> for Box<dyn Error>`, and what fails is that
// impl's own bound — `Boom` is no `Error`, so there is nothing to box as one.
// rustc words it the same way (`couldn't convert the error`), and this build
// keeps its own sentence under the code.
//
// A refusal here is the pair's, not the shape's: `items/qmark_box_dyn_error.rs`
// pins the same `?`, from the same `str::parse`, into the same box when the
// error type does implement `Error`. Which is why the code split is decided by
// the impl rows that exist for the target, not by the body returning a box.
// ---
use std::error::Error;

struct Boom;

fn guarded() -> Result<(), Boom> {
    Err(Boom)
}

fn main() -> Result<(), Box<dyn Error>> {
    guarded()?;
    println!("unreachable");
    Ok(())
}
