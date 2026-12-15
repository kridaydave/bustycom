// kind = "pass"
// stdout = "5 true\n0 false\n5 true\n"
// exit = 0
//
// `Cell::take` over a struct: the default is the type's own `Default` impl, so the
// generic body (`T::default()`) is what is under test here and not a primitive's
// zero. `syn` writes exactly this shape in `cell_clone` — take the cursor, copy it,
// put it back — where `T` is a struct with `#[derive(Default, Clone, Copy)]`.
// ---
use std::cell::Cell;

#[derive(Default, Clone, Copy)]
struct Cursor {
    at: u8,
    done: bool,
}

fn main() {
    let c = Cell::new(Cursor { at: 5, done: true });
    let first = c.get();
    println!("{} {}", first.at, first.done);
    let taken = c.take();
    let after = c.get();
    println!("{} {}", after.at, after.done);
    println!("{} {}", taken.at, taken.done);
}
