// kind = "refuse"
// code = "BUSTY002"
// stdout = "255 0\n"
// exit = 0
//
// `core::num::Saturating` is a value type whose whole usable surface is operator
// impls on its instantiations -- rustc has no `new` and no `get`, so a program
// builds `Saturating(250u8) + Saturating(10u8)` and reads `.0`. Both impl shapes
// std uses are out of reach here. A per-primitive `impl Add for Saturating<u8>` is
// a concrete impl on an instantiated generic type, which this build registers as
// `W<{generic}>` and cannot dispatch -- the same program by hand is `E0369 cannot
// add W<{generic}> to W<{generic}>`. A generic impl whose parameter is bounded by
// `core::ops::Add` with its `Output` binding cannot resolve that bound at all, while
// the same trait in an impl head resolves. And the one shape that does dispatch, an
// unbound impl adding the two payloads, prints `4` for this program where rustc
// prints `255` -- a saturating add that wraps, which is the wrong answer at exactly
// the bound the name exists for. Refused by name until operator dispatch reaches a
// concrete impl on an instantiated type.
//
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the import and never reaches it.
// ---
use core::num::Saturating;

fn main() {
    let sum = Saturating(250u8) + Saturating(10u8);
    let floor = Saturating(3u8) - Saturating(5u8);
    println!("{} {}", sum.0, floor.0);
}
