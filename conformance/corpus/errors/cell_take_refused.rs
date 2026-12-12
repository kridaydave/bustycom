// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n7\n"
// exit = 0
//
// `Cell::take` is declared and not built: rustc's needs `T: Default`, and this build
// has no `Default` to call. It is refused **by name** — the operation it names is not
// implemented — rather than answered with a value, and the refusal is a surface
// (`BUSTY002`) rather than an internal invariant (`BUSTY001`), which is what the
// backend's fallback now says for every intrinsic a splice declares and no emission
// implements.
// ---
use std::cell::Cell;

fn main() {
    let c = Cell::new(7u8);
    println!("{}", c.get());
    println!("{}", c.take());
}
