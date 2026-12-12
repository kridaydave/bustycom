// kind = "pass"
// stdout = "3\n3\n"
// exit = 0
//
// A trait whose parameter carries a default: a use that writes no argument takes
// it, so `impl Add for P` is an impl of `Add<P>` for `P`, and a bound that writes
// only the associated-type binding is the instantiation that default names.
// Reading the default as "no argument" made this spelling, which every operator
// trait is written in, fail with E0107.
// ---
trait Add<Rhs = Self> {
    type Output;
    fn plus(&self, rhs: Rhs) -> Self::Output;
}

#[derive(Copy, Clone)]
struct P {
    v: i64,
}

impl Add for P {
    type Output = P;
    fn plus(&self, rhs: P) -> P {
        P { v: self.v + rhs.v }
    }
}

fn sum<T: Add<Output = T>>(a: T, b: T) -> T {
    a.plus(b)
}

fn main() {
    let a = P { v: 1 };
    let b = P { v: 2 };
    println!("{}", a.plus(b).v);
    println!("{}", sum(a, b).v);
}
