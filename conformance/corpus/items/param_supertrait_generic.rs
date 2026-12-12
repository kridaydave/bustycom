// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// A supertrait whose argument is the sub-trait's own parameter: `trait Sub<T>:
// Shl2<T>` is a different promise at every `T`, and `impl Sub<u8> for W` owes
// `Shl2<u8>` — the argument the impl header wrote, not the parameter's name.
// ---
trait Shl2<Rhs> {
    fn sh(&self) -> i64;
}

trait Sub<T>: Shl2<T> {
    fn sub(&self) -> i64;
}

struct W {
    v: i64,
}

impl Shl2<u8> for W {
    fn sh(&self) -> i64 {
        self.v * 2
    }
}

impl Sub<u8> for W {
    fn sub(&self) -> i64 {
        self.sh() + 1
    }
}

fn main() {
    let w = W { v: 4 };
    println!("{}", w.sub());
}
