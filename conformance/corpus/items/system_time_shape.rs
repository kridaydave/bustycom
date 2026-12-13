// kind = "pass"
// stdout = "16\n0 0\n5 0\ntrue true\n16 true\n"
// exit = 0
//
// `SystemTime` is a wall-clock type, so this case prints no reading: it pins the
// shape instead. The width is rustc's 16, `UNIX_EPOCH` is the epoch at zero, five
// seconds added to the epoch come back as five seconds, a later reading is greater
// than the epoch and the reversed distance is an `Err`, and the error type is the
// same 16 bytes. Both spellings of the epoch are compared, because a crate writes
// whichever of the two it imports. Nothing here asks the machine what time it is,
// which is why the bytes are the same on every host and every day.
// ---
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
