// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A trait implemented for `&[T]` is reached from a `Vec<T>` through the slice
// the vector derefs to: `values.outer()` on a `Vec<u32>` whose trait method is
// written for `&[u32]`, the shape syn's `self.attrs.outer()` writes.
// ---
trait Outer {
    fn outer(self) -> u32;
}

impl Outer for &[u32] {
    fn outer(self) -> u32 {
        let mut n = 0;
        for x in self {
            n = n + *x;
        }
        n
    }
}

struct Attrs {
    values: Vec<u32>,
}

fn main() {
    let a = Attrs { values: vec![1, 2] };
    println!("{}", a.values.outer());
}
