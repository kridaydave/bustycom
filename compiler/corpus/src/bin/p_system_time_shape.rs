// `SystemTime`'s shape, and no reading of the clock: the width rustc lays out, the
// epoch at zero, five seconds added and read back, both directions of a distance, and
// the two spellings of the epoch. Every line is what rustc prints for this program.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() {
    println!("{}", core::mem::size_of::<SystemTime>());
    let zero = UNIX_EPOCH.duration_since(UNIX_EPOCH).unwrap();
    println!("{} {}", zero.as_secs(), zero.subsec_nanos());
    let later = UNIX_EPOCH.checked_add(Duration::from_secs(5)).unwrap();
    let d = later.duration_since(UNIX_EPOCH).unwrap();
    println!("{} {}", d.as_secs(), d.subsec_nanos());
    println!("{} {}", later > UNIX_EPOCH, UNIX_EPOCH.duration_since(later).is_err());
    println!("{} {}", core::mem::size_of::<std::time::SystemTimeError>(), UNIX_EPOCH == SystemTime::UNIX_EPOCH);
}
