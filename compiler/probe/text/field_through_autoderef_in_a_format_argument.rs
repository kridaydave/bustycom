// A field reached through autoderef, inside a formatting argument. rustc prints `21` twice.
//
// The reduction matters more than the program, because three neighbours of it are green:
// `let v: i64 = t.0.0;` compiles, `println!("{}", o.0.0)` on a plain `Outer(Inner(i64))`
// prints `7 7`, and `println!("{}", t.0)` through the same `Deref` prints `21`. The
// refusal needs the nested field *and* the autoderef together, which is why it reads as a
// formatting macro's own argument parser narrowing its reduction before the field walk
// rather than as a defect in deref or field handling:
//
//   BUSTY002: a `println!` whose arguments are not expressions,
//   because expected an identifier, found `0.0`
//
// It is loud rather than a wrong value, so the shape is recorded here rather than worked
// around: a probe is where a known divergence lives until the parser stops narrowing.
use std::ops::Deref;

struct Meters(i64);

struct Trip(Meters);

impl Deref for Trip {
    type Target = Meters;

    fn deref(&self) -> &Meters {
        &self.0
    }
}

impl Meters {
    fn get(&self) -> i64 {
        self.0
    }
}

fn main() {
    let t = Trip(Meters(21));
    println!("{}", t.0.0);
    println!("{}", t.get());
    println!("{}", t.0.0);
}
