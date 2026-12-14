// kind = "error"
// code = "E0277"
//
// `ExactSizeIterator` requires `Iterator`: an `impl ExactSizeIterator` for a type
// that is not an iterator fails the supertrait bound in both compilers.
// ---
struct SizedOnly {
    n: u32,
}

impl ExactSizeIterator for SizedOnly {
    fn len(&self) -> usize {
        0
    }
}

fn main() {
    let x = SizedOnly { n: 1 };
    println!("{}", x.n);
}
