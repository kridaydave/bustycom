// kind = "pass"
// stdout = "1 first\n2 second\ndone\n"
// exit = 0
//
// `&mut *boxed` where `boxed: Box<dyn fmt::Write>` — the reborrow anyhow's
// `Indented` is built through. The star was `E0614 type `Box<dyn Write>` cannot
// be dereferenced`: `smart_deref_target` had no `Ty::Dyn` arm, so an object's two
// words were not a place at all. They are its own reference — the value's address
// beside its table's — exactly as a boxed slice's pair is the slice, so the star
// is a retype and the borrow is those two words copied out.
//
// Two seams had to move with it: the backend's place walk learns the same retype
// (`Projection::Deref` over a `Ty::Dyn` local), and a borrow whose destination is
// a trait object loads the pair instead of storing one pointer — a pointer to the
// pair would be a `&&mut dyn`.
//
// The dispatch runs through the copy: each call reaches the sink's own
// `write_str`, counted and printed from inside it, so a table read out of a pair
// that had been copied wrong would print the wrong number or nothing. rustc
// prints these bytes.
// ---
use core::fmt::{self, Write};

struct Screaming {
    calls: i64,
}

impl Write for Screaming {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.calls = self.calls + 1;
        println!("{} {}", self.calls, s);
        fmt::Result::Ok(())
    }
}

fn main() {
    let mut boxed: Box<dyn Write> = Box::new(Screaming { calls: 0 });
    {
        let again: &mut dyn Write = &mut *boxed;
        let _ = again.write_str("first");
        let _ = again.write_str("second");
    }
    println!("done");
}
