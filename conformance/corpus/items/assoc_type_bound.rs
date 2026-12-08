// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// Bounds on the associated type: `type Buffer: Show` is checked against the
// binding the impl gives, and `: 'static` is accepted, which every binding this
// build can write satisfies.
// ---
trait Show {
    fn show(&self) -> i64;
}

trait Sealed {
    type Buffer: Show + 'static;
    fn take(self) -> Self::Buffer;
}

struct B {
    n: i64,
}

impl Show for B {
    fn show(&self) -> i64 {
        self.n
    }
}

impl Sealed for u8 {
    type Buffer = B;
    fn take(self) -> Self::Buffer {
        B { n: self as i64 * 2 }
    }
}

fn double<T: Sealed>(v: T) -> i64 {
    v.take().show()
}

fn main() {
    println!("{}", double(21u8));
}
