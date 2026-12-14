// `Duration`'s arithmetic, which was the refusal `refusals/duration_checked_add_refused.rs`
// until the compiler computed rustc's own answers. The subtraction that underflows
// is the question the refusal was about: `600ms - 1500ms` is `None`, and a build
// that wrapped `u64` seconds would print a huge number instead.
use std::time::Duration;

fn main() {
    let one_five = Duration::from_millis(1500);
    let six = Duration::from_millis(600);
    println!("checked_sub_none {}", six.checked_sub(one_five).is_none());
    println!("saturating_sub {}", six.saturating_sub(one_five).as_secs());
    let difference = one_five - six;
    println!("difference {} {}", difference.as_secs(), difference.subsec_millis());
    let carry = Duration::new(0, 999_999_999) + Duration::new(0, 1);
    println!("carry {} {}", carry.as_secs(), carry.subsec_nanos());
    println!("millis {}", Duration::new(3, 250_000_000).as_millis());
    println!("secs_f64 {}", Duration::new(1, 500_000_000).as_secs_f64());
    println!("max_mul_none {}", Duration::MAX.checked_mul(2).is_none());
}
