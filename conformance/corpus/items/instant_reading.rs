// kind = "pass"
// stdout = "ordered true true\nequal true\ngap_small true\nsince_small true\nchecked_since true\nsame_zero true\nsaturating_zero true\nelapsed_small true\nplus true\nplus_zero true\nminus_one true\nchecked_add true\nself_sub true\n"
// exit = 0
//
// `Instant`, which used to be absent from this build. The monotonic clock cannot go
// backwards, so the case prints properties of a pair of readings rather than a time:
// the order, the distance, `since`/`elapsed` staying under a minute, and the
// arithmetic in both directions. Every line is the same on any host at any speed,
// which is what lets the two compilers be compared byte for byte.
// ---
use std::time::{Duration, Instant};

fn main() {
    // Two readings of the monotonic clock, which cannot go backwards: every line
    // below is a *property* of the pair, never a time, so both compilers print the
    // same bytes on any host at any speed.
    let first = Instant::now();
    let second = Instant::now();
    println!("ordered {} {}", first <= second, second >= first);
    println!("equal {}", first == first);
    let gap = second - first;
    println!("gap_small {}", gap < Duration::from_secs(60));
    println!("since_small {}", second.duration_since(first) < Duration::from_secs(60));
    println!("checked_since {}", second.checked_duration_since(first).is_some());
    println!("same_zero {}", first.checked_duration_since(first).unwrap().is_zero());
    println!("saturating_zero {}", first.saturating_duration_since(first).is_zero());
    println!("elapsed_small {}", first.elapsed() < Duration::from_secs(60));
    let later = first + Duration::from_secs(1);
    println!("plus {}", later > first);
    println!("plus_zero {}", (first + Duration::ZERO) == first);
    println!("minus_one {}", (later - Duration::from_nanos(1)) < later);
    println!("checked_add {}", first.checked_add(Duration::ZERO).is_some());
    println!("self_sub {}", (first - first).is_zero());
}
