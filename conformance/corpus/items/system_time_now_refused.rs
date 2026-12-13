// kind = "refuse"
// stdout = "true\n"
// exit = 0
// code = "BUSTY002"
//
// `SystemTime::now` reads the machine's clock, and this build does not take that
// reading. It is refused **at the call by the method's name** rather than answered
// with an invented moment, because a program built on a fabricated reading would be
// a program rustc gives a different answer to. The `stdout` and `exit` lines are
// what rustc does with the program; bustc stops at the call and never reaches the
// print.
// ---
use std::time::SystemTime;
fn main(){ let t = SystemTime::now(); println!("{}", t.checked_add(std::time::Duration::from_secs(1)).is_some()); }
