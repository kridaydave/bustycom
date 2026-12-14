// A guarded `match` arm: `pattern if condition => …`, the guard asked after the
// pattern bound its names and the next arm tried when it answers false. This is
// the question `refusals/match_guard.rs` asked while a guarded arm was refused by
// name.
//
// Four shapes, because a guard is one rule and four ways to break it: a guard
// over a binding (`b if b.is_ascii()`, the predicate `proc-macro2`'s lexer
// writes), three guarded arms in a row over one `Option`, a variant payload read
// by the guard that fails into a second arm binding the same payload, and a guard
// on a nested pattern's own binding.
enum Level {
    Low(i64),
    High(i64),
}

fn bucket(level: Option<i64>) -> &'static str {
    match level {
        Some(n) if n > 100 => "big",
        Some(n) if n > 10 => "medium",
        Some(_) => "small",
        None => "none",
    }
}

fn ascii(byte: u8) -> i64 {
    match byte {
        b if b.is_ascii() => 1,
        _ => 0,
    }
}

fn pick(level: Level) -> i64 {
    match level {
        Level::High(v) if v > 100 => v,
        Level::High(v) => v + 1,
        Level::Low(v) => -v,
    }
}

fn total(pair: Result<(i64, i64), i64>) -> i64 {
    match pair {
        Ok((a, b)) if a == b => a + b,
        Ok((a, b)) => a * b,
        Err(e) => e,
    }
}

fn main() {
    println!("{} {} {} {}", bucket(Some(500)), bucket(Some(50)), bucket(Some(5)), bucket(None));
    println!("{} {} {}", ascii(b'a'), ascii(200u8), ascii(0));
    println!("{} {} {}", pick(Level::High(500)), pick(Level::High(5)), pick(Level::Low(7)));
    println!("{} {} {}", total(Ok((3, 3))), total(Ok((3, 4))), total(Err(9)));
}
