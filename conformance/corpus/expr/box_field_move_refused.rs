// kind = "refuse"
// code = "BUSTY002"
// stdout = "x 1\nP 1\n"
// exit = 0
//
// Moving the pointee out of a box that lives in a struct field. The box itself
// moves out of the field now (see `items/box_field_move.rs`); what this build has
// not written is the unboxing that follows, where the value leaves the allocation
// and the block is released while the parent's slot is still the parent's to cut.
// Refused by name rather than answered with a copy: the pointee here owns a buffer,
// and a copy would leave one allocation behind two owners.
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
