// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `core::ops::Range` reached this file as a `refuse` case: `use core::ops::Range;`
// named an item the module did not build yet, and the range *values* were declared
// after that case landed. With `Range`/`RangeFrom`/`RangeTo`/`RangeInclusive` built and
// `a..b` typing as one, the import resolves and a range can be passed by value —
// the shape a real crate writes when it takes `Range<usize>` in a signature. The
// case is promoted rather than deleted: the resolution it used to refuse is now
// pinned, so a regression shows up as this file failing rather than as silence.
// ---
use core::ops::Range;

fn width(range: Range<usize>) -> usize {
    range.end - range.start
}

fn main() {
    println!("{}", width(0..3));
}
