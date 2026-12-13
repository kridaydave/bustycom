// kind = "error"
// code = "E0038"
// rustc_code = "none"
// notes = "rustc refuses with `the `b` method cannot be invoked on a trait object` and no code; this build before the fix compiled it and printed `8 8`"
//
// A method the declaration restricted with `where Self: Sized` holds for every type
// an impl can be written for and for none that `dyn` stands for, so rustc refuses the
// call through the object instead of dispatching it.
//
// The program carries the proof of the wrongness: `d.b()` through the table ran `W`'s
// method and printed the same `8` the concrete call prints, so a build that keeps the
// method in the vtable answers the second half of the line as if the object were a
// `W`. Both calls sit in one `println!` so no half-refusal can be mistaken for the
// refusal. The method is *required* rather than provided here for one reason: the
// first head of the provided-method unit could not compile a default body at all, so
// a row using one would read as a refusal for the wrong cause on that build — this
// shape isolates the vtable rule.
// ---
trait Gauge {
    fn a(&self) -> u64;
    fn b(&self) -> u64
    where
        Self: Sized;
}

struct W {
    v: u64,
}

impl Gauge for W {
    fn a(&self) -> u64 {
        self.v
    }
    fn b(&self) -> u64 {
        self.v + 1
    }
}

fn main() {
    let w = W { v: 7 };
    let d: &dyn Gauge = &w;
    println!("{} {}", w.b(), d.b());
}
