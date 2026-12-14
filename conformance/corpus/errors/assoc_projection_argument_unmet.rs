// kind = "error"
// code = "E0277"
//
// The other half of `projection_trait_argument_bound`: `A` is bound by a trait whose
// declaration puts nothing on its associated type (`trait Plain { type Error; }`), so
// `IntoDes<A::Error>` owes `A::Error: Err1` with no sentence anywhere promising it.
// rustc refuses, and so must this build — the rule answers from a declaration that
// constrains the name, never from the fact that a projection over a parameter exists.
// ---
trait Err1 {
    fn code(&self) -> i64;
}

trait Plain {
    type Error;
}

trait IntoDes<E: Err1> {
    type Out;
    fn into_it(self) -> i64;
}

struct N {
    v: i64,
}

impl Err1 for N {
    fn code(&self) -> i64 {
        self.v
    }
}

struct P {
    n: i64,
}

impl Plain for P {
    type Error = N;
}

struct Wrap<A> {
    a: A,
}

impl<A> IntoDes<A::Error> for Wrap<A>
where
    A: Plain,
{
    type Out = i64;
    fn into_it(self) -> i64 {
        let w = Wrap { a: self.a };
        w.into_it()
    }
}

fn main() {
    let w = Wrap { a: P { n: 1 } };
    println!("{}", w.into_it());
}
