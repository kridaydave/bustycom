// kind = "refuse"
// code = "BUSTY002"
// stdout = "x 1\nP 1\n"
// exit = 0
//
// Moving the pointee out of a box that lives in a struct field. rustc moves the
// field's box into the new binding; this build has no per-field move state, so the
// parent would keep a box it frees and whose pointee it drops again — a double free
// of the allocation, not a leak. Refused by name, on the same rule that refuses a field read of an owning value.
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
