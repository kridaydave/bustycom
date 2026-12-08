// kind = "error"
// code = "E0277"
//
// An impl of a subtrait whose type does not implement the supertrait: `Encode`
// requires `Sealed`, and a trait is only implemented where every supertrait is.
// ---
trait Sealed {
    type Buffer;
    fn write(self, buf: &mut Self::Buffer) -> i64;
}

trait Encode: Sealed {
    fn encode(self) -> i64;
}

struct Buf {
    n: i64,
}

struct Mark {
    n: i64,
}

impl Encode for Mark {
    fn encode(self) -> i64 {
        self.n
    }
}

fn main() {
    println!("x");
}
