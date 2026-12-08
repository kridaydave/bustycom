// kind = "error"
// code = "E0437"
//
// An impl that binds an associated type its trait does not declare.
// ---
trait Sealed {
    fn write(self) -> i64;
}

struct Buf {
    n: i64,
}

impl Sealed for Buf {
    type Buffer = i64;
    fn write(self) -> i64 {
        self.n
    }
}

fn main() {
    println!("x");
}
