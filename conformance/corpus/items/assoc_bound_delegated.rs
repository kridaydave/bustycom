// kind = "pass"
// stdout = "15\n103\n1007\n2009\n4\n"
// exit = 0
//
// A bound on an associated type, answered by the trait that *declares* it rather
// than by an impl. serde writes this shape for every accessor it delegates — `impl
// SeqAccess<'de> for &mut A where A: SeqAccess<'de>` binding `type Error` to
// `A::Error` — and the binding owes `A::Error: Error`. No impl of `Error` can answer that for
// an open `A`: `trait SeqAccess<'de> { type Error: Error; }` is the sentence that
// promises it, so a projection over a parameter that names the declaring trait
// (directly, or through a supertrait as `Sub: Seq` does here) inherits the
// declaration's bound on that same name.
//
// The `Wrap` and `SubWrap` blocks bind their associated type to a projection, and
// both run: 5 + 10 and 3 + 100. The last two rows are the `where T::A: B` and
// `<T as Trait>::A: B` spellings of the same promise.
// ---
trait Show {
    fn show(&self) -> i64;
}

trait Seq {
    type Error: Show;
    fn next(&mut self) -> i64;
}

struct N(u8);

impl Show for N {
    fn show(&self) -> i64 {
        self.0 as i64
    }
}

struct S {
    v: i64,
}

impl Seq for S {
    type Error = N;
    fn next(&mut self) -> i64 {
        self.v
    }
}

impl<A> Seq for &mut A
where
    A: Seq,
{
    type Error = A::Error;
    fn next(&mut self) -> i64 {
        (**self).next()
    }
}

struct Wrap<A> {
    inner: A,
}

impl<A> Seq for Wrap<A>
where
    A: Seq,
{
    type Error = A::Error;
    fn next(&mut self) -> i64 {
        self.inner.next() + 10
    }
}

trait Sub: Seq {}

struct Deep {
    w: i64,
}

impl Seq for Deep {
    type Error = N;
    fn next(&mut self) -> i64 {
        self.w
    }
}

impl Sub for Deep {}

struct SubWrap<A> {
    inner: A,
}

impl<A> Seq for SubWrap<A>
where
    A: Sub,
{
    type Error = A::Error;
    fn next(&mut self) -> i64 {
        self.inner.next() + 100
    }
}

fn take<A: Seq>(a: A) -> i64
where
    A::Error: Show,
{
    let mut a = a;
    a.next() + 1000
}

fn qualified<A: Seq>(a: A) -> i64
where
    <A as Seq>::Error: Show,
{
    let mut a = a;
    a.next() + 2000
}

fn main() {
    let mut w = Wrap { inner: S { v: 5 } };
    println!("{}", w.next());
    let mut d = SubWrap { inner: Deep { w: 3 } };
    println!("{}", d.next());
    println!("{}", take(S { v: 7 }));
    println!("{}", qualified(S { v: 9 }));
    let n = N(4);
    println!("{}", n.show());
}
