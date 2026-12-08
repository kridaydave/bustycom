// kind = "pass"
// stdout = "11 15 19 7 8\n"
// exit = 0
//
// a closure parameter is a binding a transcriber writes, so it is renamed per
// expansion exactly as a `let` is, and it is in scope for the closure's body only:
// the statement after the closure — a `let`, or the bare statement `bare!` writes —
// still sees the outer binding. A parameter whose
// *type* is a group is a type, not a destructuring parameter.
// ---
macro_rules! add_to {
    ($e:expr) => {{ let f = |x: i64| x + $e; f(1) }};
}
macro_rules! make {
    ($e:expr) => { |x: i64| x + $e };
}
macro_rules! scoped {
    ($e:expr) => {{ let x = 7; let f = |x: i64| x + 1; let g = f(1); x + $e + g }};
}
macro_rules! bare {
    ($e:expr) => {{ let x = 7; |x: i64| x + 1; x + $e }};
}
macro_rules! typed {
    ($e:expr) => {{ let f = |g: fn(i64) -> i64| g(1) + $e; f(add) }};
}
fn add(x: i64) -> i64 { x + 6 }
fn main() {
    let x = 10;
    let f = make!(x);
    println!("{} {} {} {} {}", add_to!(x), f(5), scoped!(x), typed!(0), bare!(1));
}
