// kind = "error"
// code = "E0277"
//
// The other half of `assoc_bound_delegated`: a binding that reads through a
// parameter inherits only the bound the declaration puts on *that* name. `Wrap`
// binds `Out` to `A::Raw`, and `Maker` declares `type Raw;` with nothing after it,
// so nothing says `A::Raw: Show`; `Held` binds `Out` to `A::Held`, which the
// declaration does constrain — by `Other`, not by `Show`. A rule that answered
// "the declaring trait constrains some associated type, so this projection is
// fine" would accept both, which is why both are written here.
// ---
trait Show {
    fn show(&self) -> i64;
}

trait Other {
    fn other(&self) -> i64;
}

trait Maker {
    type Out: Show;
    type Raw;
    type Held: Other;
    fn raw(&self) -> i64;
}

trait Seal {
    type Out: Show;
}

struct M {
    v: i64,
}

impl Show for M {
    fn show(&self) -> i64 {
        self.v
    }
}

impl Other for M {
    fn other(&self) -> i64 {
        self.v + 1
    }
}

impl Maker for M {
    type Out = M;
    type Raw = i64;
    type Held = M;
    fn raw(&self) -> i64 {
        self.v
    }
}

struct Wrap<A> {
    inner: A,
}

impl<A> Seal for Wrap<A>
where
    A: Maker,
{
    type Out = A::Raw;
}

struct Held<A> {
    inner: A,
}

impl<A> Seal for Held<A>
where
    A: Maker,
{
    type Out = A::Held;
}

fn main() {
    println!("{}", M { v: 1 }.raw());
}
