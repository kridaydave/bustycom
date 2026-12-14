// kind = "pass"
// stdout = "true false true false\n"
// exit = 0
// ---
// An ordering on two raw pointers is rustc's `PartialOrd for *const T`: the
// addresses compared as unsigned integers, so within one allocation it is the
// index order. Equality on raw pointers was already lowered this way; the four
// ordered operators are the same `ptrtoint` pair under a different predicate,
// and a compiler that refuses them cannot read the bound checks a crate writes
// over its own range.
fn main() {
    let a = [1u8, 2, 3, 4];
    let start = a.as_ptr();
    let second = unsafe { start.add(1) };
    let end = unsafe { start.add(4) };
    println!("{} {} {} {}", start < second, second > end, start <= start, end <= start);
}
