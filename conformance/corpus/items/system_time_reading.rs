// kind = "pass"
// stdout = "before_earlier true\nbefore_back 1\nreverse_err true\nchecked_sub true\nplus_100 100\nback_60 60\nchecked_add_none true\nafter_epoch true\nsince_epoch true\nelapsed_small true\nrecent_minus true\nsize 16\n"
// exit = 0
//
// `SystemTime` read from the machine, which used to be refused by name. The wall
// clock is observable, so nothing here prints a reading: the epoch arithmetic is
// exact, a moment *before* the epoch is a real moment (rustc stores a negative
// second beside a nanosecond count, and a build that saturated at the epoch would
// answer `false` to the first line), and the reading this process took is after the
// epoch, past the year 2001, and recent.
// ---
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() {
    // The epoch is the zero of the wall clock, and a moment before it is a real
    // moment: rustc stores it as a negative second beside a nanosecond count.
    let before = UNIX_EPOCH - Duration::from_nanos(1);
    println!("before_earlier {}", before < UNIX_EPOCH);
    println!("before_back {}", UNIX_EPOCH.duration_since(before).unwrap().subsec_nanos());
    println!("reverse_err {}", before.duration_since(UNIX_EPOCH).is_err());
    println!("checked_sub {}", UNIX_EPOCH.checked_sub(Duration::from_nanos(1)).is_some());

    let later = UNIX_EPOCH + Duration::from_secs(100);
    println!("plus_100 {}", later.duration_since(UNIX_EPOCH).unwrap().as_secs());
    let back = later - Duration::from_secs(40);
    println!("back_60 {}", back.duration_since(UNIX_EPOCH).unwrap().as_secs());
    println!("checked_add_none {}", SystemTime::UNIX_EPOCH.checked_add(Duration::MAX).is_none());

    // The machine's own clock, read as a property: it is after the epoch, it is
    // past the year 2001, and the reading this process just took is recent.
    let now = SystemTime::now();
    println!("after_epoch {}", now > UNIX_EPOCH);
    println!("since_epoch {}", now.duration_since(UNIX_EPOCH).unwrap().as_secs() > 1_000_000_000);
    println!("elapsed_small {}", now.elapsed().unwrap() < Duration::from_secs(60));
    println!("recent_minus {}", now.checked_sub(Duration::from_secs(3600)).unwrap() < now);

    println!("size {}", core::mem::size_of::<SystemTime>());
}
