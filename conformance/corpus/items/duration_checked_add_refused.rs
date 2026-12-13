// kind = "refuse"
// stdout = "2\n"
// exit = 0
// code = "BUSTY002"
//
// `Duration::checked_add` saturates at `MAX` in rustc, and this build does not model
// that overflow. It is refused **by the method's own name at the call** rather than
// answered, because a saturation point this compiler invented would be a program
// built from a number rustc never produces. The `stdout` and `exit` lines are what
// rustc does with the program; bustc stops at the call and never reaches the print.
// ---
use std::time::Duration;

fn main() {
    let d = Duration::from_secs(1);
    println!("{}", d.checked_add(Duration::from_secs(1)).unwrap().as_secs());
}
