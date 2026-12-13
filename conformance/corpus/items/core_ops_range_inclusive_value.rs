// kind = "pass"
// stdout = "1 3 true\nfalse true\n3 true\n-5 false\n"
// exit = 0
//
// `RangeInclusive` as a *value*, which is the half `zmij` needs: its endpoints
// read back with `start`/`end`, `contains` answering the range check a kernel
// writes against a const bound, and `clone`. Both spellings a crate uses are
// here — a range bound to a local and one built at the call — plus the bound as
// a trait's associated const, which is how `Float::FIXED_DEC_EXP` is declared.
// rustc and this build answer the same eight lines.
// The element is written in every range below — a typed local, an element written
// in the literal, or the const-bound trait's own type. The untyped range built at
// the call, which regressed after `295af993`, is pinned end to end by
// `items/core_ops_range_contains_open_element`.
// ---
use core::ops::RangeInclusive;

trait Fixed {
    const FIXED: RangeInclusive<i32>;
}

struct Float;

impl Fixed for Float {
    const FIXED: RangeInclusive<i32> = -5..=15;
}

fn main() {
    let r: RangeInclusive<i32> = 1..=3;
    println!("{} {} {}", *r.start(), *r.end(), r.contains(&2));
    println!("{} {}", (1..=3i32).contains(&4), (10..=1).is_empty());
    let s = r.clone();
    println!("{} {}", *s.end(), Float::FIXED.contains(&7));
    println!("{} {}", *Float::FIXED.start(), Float::FIXED.contains(&16));
}
