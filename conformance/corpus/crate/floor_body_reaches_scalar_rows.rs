// kind = "pass"
// stdout = "1 0 2 0\n"
// exit = 0
//
// A floor body imposes the demands of what it calls. `Cell::take` is
// `self.replace(T::default())`, so a crate that writes `Cell` and `take` and never
// writes `default` still type-checks a body that needs the scalar `Default` rows —
// the rows exist because the *floor's own text* reaches them, not because the crate
// named them. The demand set is closed over the spliced bodies for exactly this,
// and the two payload widths here are the point: `u64` and `i32` are two rows, so a
// closure that had been special-cased to one width would pass the older case and
// fail this one.
//
// This is the shape two green landings broke: giving `Cell::take` rustc's body was
// correct alone, and demand-splicing the scalar rows was correct alone; together a
// crate that names neither got a floor with no `Default` to call. A pre-merge build
// cannot see it — the failure is in a floor body's demand, not in the compiler's
// own types — so this case is the gate that can.
// ---
use std::cell::Cell;

fn main() {
    let wide = Cell::new(1u64);
    let narrow = Cell::new(2i32);
    println!("{} {} {} {}", wide.take(), wide.get(), narrow.take(), narrow.get());
}
