// kind = "refuse"
// stdout = "false\n"
// exit = 0
// code = "BUSTY002"
//
// A range literal built at the call, whose element is still open when
// `contains(&T)` asks for a borrow of it. The borrow reaches the checker with
// an element no evidence has settled, and this build refuses it rather than
// guessing the width — the wall names the reference it met. The same call on a
// range whose element is written (an element written in the literal, or a typed local)
// answers, and that is the shape a kernel writes: `zmij` asks
// `Float::FIXED_DEC_EXP.contains(&dec_exp)` of a typed const bound.
//
// This case exists because the untyped form *did* answer on `295af993` and stopped
// when #334 reworked references to a type parameter. When that is repaired the
// case compiles, and the rig will demand it be promoted to `pass` in the same
// commit — a tripwire, not a promise.
// ---
use core::ops::RangeInclusive;

fn main() {
    let k = 4;
    println!("{}", (1..=3).contains(&k));
}
