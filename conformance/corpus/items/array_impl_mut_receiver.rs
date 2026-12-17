// kind = "pass"
// stdout = "36\n"
// exit = 0
//
// `impl<const N: usize, T: Bump> Bump for [T; N]` with a `&mut self` receiver: the
// exclusive borrow of an open-element array is the mutable slice view, so the body
// walks `self.iter_mut()` and writes through the elements the caller's array holds.
// The call builds the pair from the array's place with the write still reaching it —
// a receiver mapped to a shared view would refuse the write, and one borrowed thin
// would hand a two-word parameter a one-word address.
// ---
trait Bump {
    fn bump(&mut self) -> i64;
}

struct Val(i64);

impl Bump for Val {
    fn bump(&mut self) -> i64 {
        self.0 += 10;
        self.0
    }
}

impl<const N: usize, T: Bump> Bump for [T; N] {
    fn bump(&mut self) -> i64 {
        let mut total = 0;
        for e in self.iter_mut() {
            total += e.bump();
        }
        total
    }
}

fn main() {
    let mut a: [Val; 3] = [Val(1), Val(2), Val(3)];
    println!("{}", a.bump());
}
