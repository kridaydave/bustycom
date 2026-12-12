// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `proc-macro2` 1.0.107 writes `use core::ops::RangeBounds;` in `src/lib.rs:189`
// and `R: RangeBounds<usize>` in `subspan`. This case was registered as a refusal
// when the trait did not exist; it is a program now that `core::ops` declares the
// trait and its two methods in the floor source, and the name it carries is the
// one the scoreboard row still holds. The bare `0..3` is the interesting half:
// rustc pins the element type to `usize` from the bound, and so does this build.
// ---
use core::ops::RangeBounds;

fn pick<R: RangeBounds<usize>>(range: R) -> usize {
    let _ = range;
    7
}

fn main() {
    println!("{}", pick(0..3));
}
