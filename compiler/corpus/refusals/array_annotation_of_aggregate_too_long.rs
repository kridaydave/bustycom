// The body annotation is the length site the checker owns, and its measure is
// the whole type rather than the length: `[P; 2]` is 80000 elements.
struct P {
    a: [i64; 40000],
}

fn main() {
    let one = P { a: [0; 40000] };
    let two = P { a: [1; 40000] };
    let ps: [P; 2] = [one, two];
    println!("{}", ps.len());
}
