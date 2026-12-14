// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// `Duration::checked_add`, which this build refused by name until it computed
// rustc's own answer: the seconds carry first and the nanosecond sum is normalised
// against a whole second only when it reaches one. The header keeps the name the
// case was written under — a refusal the compiler outgrew is a case that stayed.
// The `2` is what both compilers print for one second plus one.
// ---
use std::time::Duration;

fn main() {
    let d = Duration::from_secs(1);
    println!("{}", d.checked_add(Duration::from_secs(1)).unwrap().as_secs());
}
