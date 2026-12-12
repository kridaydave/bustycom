// kind = "error"
// code = "E0277"
//
// A parameterised supertrait the implementing type does not satisfy: `S`
// implements `Shl2<i64>`, and `trait U: Shl2<u8>` asks for the other
// instantiation. The obligation is asked *with* the argument, so the answer is
// rustc's E0277 naming `S: Shl2<u8>` rather than a bare `S: Shl2` no impl could
// ever have answered.
// ---
trait Shl2<Rhs> {
    fn sh(&self) -> i64;
}

struct S {
    v: i64,
}

impl Shl2<i64> for S {
    fn sh(&self) -> i64 {
        self.v
    }
}

trait U: Shl2<u8> {}

impl U for S {}

fn main() {
    let s = S { v: 1 };
    println!("{}", s.sh());
}
