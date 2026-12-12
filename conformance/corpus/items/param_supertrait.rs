// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// A supertrait written with type arguments: `trait U: Shl2<u8>` registers the
// bound at `Shl2<u8>`, and `impl U for S` on a type that really implements
// `Shl2<u8>` is accepted and reaches the method. Registration that kept only the
// trait and dropped `<u8>` asked the obligation bare, and no impl keyed with an
// argument list could ever answer it.
// ---
trait Shl2<Rhs> {
    fn sh(&self) -> i64;
}

trait U: Shl2<u8> {}

struct S {
    v: i64,
}

impl Shl2<u8> for S {
    fn sh(&self) -> i64 {
        8 + self.v
    }
}

impl U for S {}

fn main() {
    let s = S { v: 1 };
    println!("{}", s.sh());
}
