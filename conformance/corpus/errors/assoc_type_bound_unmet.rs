// kind = "error"
// code = "E0277"
//
// An impl whose binding does not implement the bound the declaration puts on the
// associated type.
// ---
trait Show {
    fn show(&self) -> i64;
}

trait Sealed {
    type Buffer: Show;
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
