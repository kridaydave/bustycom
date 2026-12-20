// kind = "pass"
// stdout = "x 1\nP 1\n"
// exit = 0
//
// Moving the pointee out of a box that lives in a struct field. The box itself
// moves out of the field now (see `items/box_field_move.rs`); what this build had
// not written was the unboxing that follows, where the value leaves the allocation
// and the block is released while the parent's slot is still the parent's to cut,
// and it refused by name rather than answer with a copy.
//
// The unboxing is written now (`typeck, mir: `&mut Box<T>` lends `&mut T`, and a
// box gives its value away through a field`): the pointee leaves, the block is
// freed, and the parent's slot is cut so its release skips the block it already
// freed. The pointee here has a `Drop` of its own, which runs where rustc runs it —
// after the print, at the end of `main` — so this row is also the check that the
// move did not drop the value early.
// ---
struct P {
    v: i64,
}

impl Drop for P {
    fn drop(&mut self) {
        println!("P {}", self.v);
    }
}

struct H {
    b: Box<P>,
}

fn main() {
    let h = H { b: Box::new(P { v: 1 }) };
    let x = *h.b;
    println!("x {}", x.v);
}
