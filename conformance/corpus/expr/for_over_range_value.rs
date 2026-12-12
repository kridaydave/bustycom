// kind = "pass"
// stdout = "6\n0\n1\n2\n3\n"
// exit = 0
//
// A loop over a range value: `for i in r`, where `r` was bound to the range `0..4`,
// walks the counter the range names exactly as `for i in 0..4` walks the counter
// written in the `in` position — rustc's `Range<i32>` is an `Iterator`. The walk
// reads the range's own `start` and `end` fields, so a range built from two locals
// is the same shape as one written with literals, and the element settles on `i32`
// rather than staying `{integer}`.
// ---
fn main() {
    let r = 0..4;
    let mut total = 0;
    for i in r {
        total += i;
    }
    println!("{}", total);

    let start = 0;
    let stop = 4;
    let walk = start..stop;
    for i in walk {
        println!("{}", i);
    }
}
