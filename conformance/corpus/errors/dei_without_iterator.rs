// kind = "error"
// code = "E0277"
//
// `DoubleEndedIterator` requires `Iterator`: an `impl DoubleEndedIterator` for a type
// that is not an iterator fails the supertrait bound in both compilers.
// ---
struct BackOnly {
    n: u32,
}

impl DoubleEndedIterator for BackOnly {
    fn next_back(&mut self) -> Option<u32> {
        None
    }
}

fn main() {
    let x = BackOnly { n: 1 };
    println!("{}", x.n);
}
