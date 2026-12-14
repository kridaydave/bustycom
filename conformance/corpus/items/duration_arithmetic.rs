// kind = "pass"
// stdout = "checked_sub_none true\nsaturating_sub 0\ndifference 0 900\nborrow 1 999999999\ncarry 1 0\nmax_add_none true\nmax_saturating 18446744073709551615\nmax_mul_none true\nmillis 3250\nmicros 3250000\nnanos 3250000000\nsecs_f64 3.25 1.000000001\nsecs_f32 3.25\nmul 1800000\norder true\n"
// exit = 0
//
// `Duration`'s arithmetic, which used to be refused by name. The subtraction that
// underflows is the row that can only pass on real arithmetic: `600ms - 1500ms` is
// `None` in rustc, and a build that wrapped `u64` seconds would print a huge number
// instead. Beside it the borrow out of the seconds, the nanosecond carry, the two
// `MAX` edges, the `u128` readings and the two float forms — each of which is a
// number both compilers print, so the row fails if any of them is invented.
// ---
use std::time::Duration;

fn main() {
    let one_five = Duration::from_millis(1500);
    let six = Duration::from_millis(600);

    // The subtraction that underflows: `600ms - 1500ms` is `None` in rustc, and
    // the saturating spelling stops at zero rather than wrapping to a huge
    // number of seconds.
    println!("checked_sub_none {}", six.checked_sub(one_five).is_none());
    println!("saturating_sub {}", six.saturating_sub(one_five).as_secs());

    // One that does not underflow, and its borrow out of the seconds.
    let difference = one_five - six;
    println!("difference {} {}", difference.as_secs(), difference.subsec_millis());
    let borrow = Duration::new(2, 0) - Duration::new(0, 1);
    println!("borrow {} {}", borrow.as_secs(), borrow.subsec_nanos());

    // The nanosecond carry on the way up, and the overflow that is `None`.
    let carry = Duration::new(0, 999_999_999) + Duration::new(0, 1);
    println!("carry {} {}", carry.as_secs(), carry.subsec_nanos());
    println!("max_add_none {}", Duration::MAX.checked_add(Duration::new(0, 1)).is_none());
    println!("max_saturating {}", Duration::MAX.saturating_add(Duration::new(1, 0)).as_secs());
    println!("max_mul_none {}", Duration::MAX.checked_mul(2).is_none());

    // The readings: whole units, and the two float forms.
    let mixed = Duration::new(3, 250_000_000);
    println!("millis {}", mixed.as_millis());
    println!("micros {}", mixed.as_micros());
    println!("nanos {}", mixed.as_nanos());
    println!("secs_f64 {} {}", mixed.as_secs_f64(), Duration::new(1, 1).as_secs_f64());
    println!("secs_f32 {}", mixed.as_secs_f32());

    // The multiply, and the ordering the two fields decide.
    let thrice = six * 3;
    println!("mul {}", thrice.as_micros());
    println!("order {}", Duration::new(1, 5) < Duration::new(1, 6));
}
