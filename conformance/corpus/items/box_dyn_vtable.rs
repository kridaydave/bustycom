// kind = "pass"
// stdout = "40 10\n"
// exit = 0
//
// Two `Box<dyn Measure>` values of different concrete types in one function: each
// call reads the *object's own* table, so `a.units()` runs `Gauge`'s method and
// `b.units()` runs `Dial`'s. The two impls answer differently on purpose
// (`reading * 10` versus `degrees + 1`), so a build that settled one table for the
// whole `dyn Measure` row — or that dispatched the first concrete type's slot for
// both — prints `40 40` instead of `40 10`.
//
// This is the per-object dispatch a borrowed error payload relies on when two
// `&dyn Expected` values of different concrete types reach the same formatting
// call: the slot number is one trait's, but the table it indexes is the value's.
// ---
trait Measure {
    fn units(&self) -> i64;
}

struct Gauge {
    reading: i64,
}

struct Dial {
    degrees: i64,
}

impl Measure for Gauge {
    fn units(&self) -> i64 {
        self.reading * 10
    }
}

impl Measure for Dial {
    fn units(&self) -> i64 {
        self.degrees + 1
    }
}

fn main() {
    let a: Box<dyn Measure> = Box::new(Gauge { reading: 4 });
    let b: Box<dyn Measure> = Box::new(Dial { degrees: 9 });
    println!("{} {}", a.units(), b.units());
}
