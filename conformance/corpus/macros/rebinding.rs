// kind = "pass"
// stdout = "11 1\n"
// exit = 0
//
// a transcriber that binds a name it already bound: the second `let` reads the
// first binding, and only later reads see the second — so the fresh names must
// follow the order the statements introduce them
// ---
macro_rules! twice {
    () => {{ let x = 10; let x = x + 1; x }};
}
fn main() {
    let x = 1;
    println!("{} {}", twice!(), x);
}
