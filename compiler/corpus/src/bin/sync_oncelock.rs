// `std::sync::OnceLock`: a cell written once. The first write wins, a second one is
// refused with the value it was handed back, and `get_or_init` leaves an
// already-written cell alone — the closure it is given here would write a different
// port and never runs.
use std::sync::OnceLock;

struct Config {
    port: i64,
}

fn main() {
    let cell = OnceLock::new();
    println!("{}", cell.get().is_none());
    println!("{}", cell.set(Config { port: 8080 }).is_ok());
    println!("{}", cell.set(Config { port: 9090 }).is_err());
    println!("{}", (*cell.get().unwrap()).port);
    println!("{}", (*cell.get_or_init(|| Config { port: 1 })).port);
}
