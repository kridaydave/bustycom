// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// A zero-sized `Cell` is a `Cell` whose value is no bytes, and rustc accepts
// reading and writing one. The backend emits nothing for either — a load of no
// bytes and a store of no bytes — rather than refusing the program: refusing here
// would be an over-refusal against rustc, and answering it with an internal
// invariant (`BUSTY001`) was the shape this case was written to catch.
// ---
use std::cell::Cell;

fn main() {
    let c = Cell::new(());
    c.get();
    c.set(());
    c.replace(());
    println!("ok");
}
