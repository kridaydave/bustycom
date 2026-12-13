// kind = "pass"
// stdout = "16\n3 0\n2 500000000 500\n1500 1500000\n1 1\n2 500 true\n18446744073709551615 999999999\n"
// exit = 0
//
// `Duration` is a layout before it is a surface: rustc's is `{ secs: u64, nanos: u32 }`
// and its width is 16 because the `u32` is padded to the `u64`'s alignment, so the
// first line is the one every other line rests on. After it, the constructors a crate
// writes (`from_secs`, `from_millis`, `from_micros`, `from_nanos`, `new`) round-trip
// through the reads a serialiser uses (`as_secs`, `subsec_nanos`) and through the
// sub-second splits, and the two constants rustc has (`ZERO`, `MAX`) read back the
// numbers it prints. Every line is rustc's own output, taken from rustc 1.99.
// ---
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
