// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// A trait instantiated at a projection: `impl<A> IntoDes<A::Error> for Wrap<A>`
// names the trait argument `A::Error`, and the trait's own parameter promises
// `E: Err1` — so the impl owes `A::Error: Err1`. No impl of `Err1` answers that for
// an open `A`; what answers it is the declaration of the trait `A` is bound by,
// `trait Seq { type Error: Err1; }`, which is a promise about every type that
// implements it. This is serde's `impl<'de, A> IntoDeserializer<'de, A::Error> for
// SeqAccessDeserializer<A>`, which is where the crate's last three assoc-type
// errors were.
//
// The same rule answers `Self::Error: Err1` inside a trait's own declaration, where
// `Self` carries the trait it is declared in — the one carrier that never writes its
// trait down as a bound.
// ---
trait Err1 {
    fn code(&self) -> i64;
}

trait Seq {
    type Error: Err1;
    fn next(&mut self) -> i64;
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

struct S {
    n: i64,
}

impl Seq for S {
    type Error = N;
    fn next(&mut self) -> i64 {
        self.n
    }
}

struct Wrap<A> {
    a: A,
}

impl<A> IntoDes<A::Error> for Wrap<A>
where
    A: Seq,
{
    type Out = i64;
    fn into_it(self) -> i64 {
        let mut s = self.a;
        s.next() + 1
    }
}

fn main() {
    let w = Wrap { a: S { n: 41 } };
    println!("{}", w.into_it());
}
