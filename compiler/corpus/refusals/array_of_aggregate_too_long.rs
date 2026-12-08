// The bound measured through an aggregate's aggregate: `[P; 2]` where `P` holds a
// 40000-element array is 80000 elements laid out, one node per element of the
// whole type, and neither the array's length nor `P`'s fields alone shows it.
struct P {
    a: [i64; 40000],
}

fn take(_p: [P; 2]) -> i64 {
    1
}

fn main() {
    println!("{}", 2);
}
