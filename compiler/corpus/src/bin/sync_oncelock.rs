// `std::sync::OnceLock`: a cell written once. The first write wins, a second one is
// refused with the value it was handed back, and `get_or_init` leaves an
// already-written cell alone — the closure it is given here would write a different
// port and never runs.
//
// `get` answers `Option<__ptr<T>>` — the one-word tag-beside-address shape — and the
// payload has to be the *argument's* type, not only a declared struct's: a scalar
// cell, a string cell and a generic reader at two instantiations are here so an
// instantiation that substitutes a struct pointee and not a scalar one cannot pass.
use std::sync::OnceLock;

struct Config {
    port: i64,
}

fn peek<T: Copy>(cell: &OnceLock<T>) -> T {
    *cell.get().unwrap()
}

fn main() {
    let cell = OnceLock::new();
    println!("{}", cell.get().is_none());
    println!("{}", cell.set(Config { port: 8080 }).is_ok());
    println!("{}", cell.set(Config { port: 9090 }).is_err());
    println!("{}", (*cell.get().unwrap()).port);
    println!("{}", (*cell.get_or_init(|| Config { port: 1 })).port);

    let count: OnceLock<i32> = OnceLock::new();
    count.set(7);
    let held = count.get().unwrap();
    println!("{}", *held);
    println!("{}", peek(&count));

    let text: OnceLock<&str> = OnceLock::new();
    text.set("hi");
    println!("{}", peek(&text));
    match text.get() {
        Some(p) => println!("{}", *p),
        None => println!("none"),
    }
}
