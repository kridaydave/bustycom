// kind = "refuse"
// code = "BUSTY002"
// stdout = "5\n"
// exit = 0
//
// A closure inside a closure that captures the outer closure's capture: rustc
// threads the name through the parent's environment, and this build has no place
// to put it, so it refuses rather than capturing the wrong local.
// ---
fn main() {
    let n = 1;
    let outer = |x: i64| {
        let inner = |y: i64| y + n;
        x + inner(1)
    };
    println!("{}", outer(3));
}
