// kind = "pass"
// stdout = "6\n4\n"
// exit = 0
//
// A closure calls a callable it captured: a function item, and a function pointer.
// ---
fn takes(x: i64) -> i64 {
    x + 2
}

fn main() {
    let f = |y: i64| takes(y) * 2;
    println!("{}", f(1));
    let g: fn(i64) -> i64 = takes;
    let h = |y: i64| g(y) + 1;
    println!("{}", h(1));
}
