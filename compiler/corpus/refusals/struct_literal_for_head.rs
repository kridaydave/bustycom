// A struct literal where a `for` head's block belongs. rustc refuses the program
// at the literal — the head's expression stops at the brace, so the grammar reads
// the braces as the loop body and then meets `field:` as a statement — and this
// build refuses it in rustc's own words at the same bytes.
struct Countdown {
    n: i64,
}

fn main() {
    for x in Countdown { n: 3 } {
        println!("{}", x.n);
    }
}
