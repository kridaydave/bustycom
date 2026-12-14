// `SystemTime` read from the machine, which was the refusal
// `refusals/system_time_now_refused.rs` until the clock reached the C runtime's
// leaf. Nothing here prints a reading — a time is different on every run and both
// compilers are compared byte for byte — so the epoch arithmetic is exact and the
// reading this process took is a property of the epoch.
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() {
    let later = UNIX_EPOCH + Duration::from_secs(100);
    println!("duration_since {}", later.duration_since(UNIX_EPOCH).unwrap().as_secs());
    let now = SystemTime::now();
    println!("after_epoch {}", now > UNIX_EPOCH);
    println!("elapsed_small {}", now.elapsed().unwrap() < Duration::from_secs(60));
    println!("checked_add {}", now.checked_add(Duration::from_secs(1)).is_some());
    println!("before_epoch {}", (UNIX_EPOCH - Duration::from_nanos(1)) < UNIX_EPOCH);
}
