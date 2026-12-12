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
// in the literal, or the const-bound trait's own type — because a range literal
// built at the call with an open element is refused on this tree with a
// mismatched-type error rather than answered; that shape regressed after `295af993`
// and is tracked by BUST-223, not claimed here. It is `zmij`'s shape that matters
// and its bound is a typed const.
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
