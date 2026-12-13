// kind = "pass"
// stdout = "true true true\ntrue true true\nfalse true true\ntrue\ntrue\n"
// exit = 0
//
// `Duration`'s order is `(secs, nanos)` lexicographic, which is what rustc's
// `PartialOrd` and `Ord` mean: a millisecond count never reaches a whole second
// through a `u32` of nanos, so the seconds decide first and the nanos break the tie.
// Both spellings are here — the operators and the named methods — plus `cmp` against
// `core::cmp::Ordering`, because a crate sorting durations reaches all three.
// ---
use std::time::Duration;

fn main() {
    let a = Duration::from_secs(1);
    let b = Duration::from_millis(1500);
    let c = Duration::from_secs(2);
    println!("{} {} {}", a < b, a == a, b > a);
    println!("{} {} {}", a <= a, c >= b, a.le(&b));
    println!("{} {} {}", a.ge(&c), a.ne(&b), a.cmp(&b) == core::cmp::Ordering::Less);
    println!("{}", c.cmp(&b) == core::cmp::Ordering::Greater);
    println!("{}", Duration::from_millis(1000) == Duration::from_secs(1));
}
