// kind = "error"
// code = "E0119"
//
// Two `impl Iterator` blocks for one type: one type is one iterator, and both
// compilers refuse the second as a conflicting implementation.
// ---
struct C {
    n: u32,
}

impl Iterator for C {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        None
    }
}

impl Iterator for C {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        None
    }
}

fn main() {
    let c = C { n: 1 };
    for v in c {
        println!("{}", v);
    }
}
