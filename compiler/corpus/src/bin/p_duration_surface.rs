// The `Duration` surface a crate reaches for, and the layout under it: the width
// printed first is rustc's (16, the `u32` padded to the `u64`'s alignment), and
// every number after it is what rustc prints for the same program.

use std::time::Duration;

fn main() {
    println!("{}", core::mem::size_of::<Duration>());
    let d = Duration::from_secs(3);
    println!("{} {}", d.as_secs(), d.subsec_nanos());
    let m = Duration::from_millis(2500);
    println!("{} {} {}", m.as_secs(), m.subsec_nanos(), m.subsec_millis());
    println!("{} {}", Duration::from_micros(1_500).subsec_micros(), Duration::from_micros(1_500).subsec_nanos());
    println!("{} {}", Duration::from_nanos(1_000_000_001).as_secs(), Duration::from_nanos(1_000_000_001).subsec_nanos());
    println!("{} {} {}", Duration::new(2, 500).as_secs(), Duration::new(2, 500).subsec_nanos(), Duration::ZERO.is_zero());
    println!("{} {}", Duration::MAX.as_secs(), Duration::MAX.subsec_nanos());
}
