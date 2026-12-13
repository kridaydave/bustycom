// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// The shape serde is written in: a trait with a lifetime parameter, a bound under a
// `for<'d>` binder at a call, and the same bound in a `where` clause on an impl.
// Lifetimes are erased, so the binder is the trait at the arguments that are left —
// and the obligation at each call is still checked against the impl that answers it.
// The `where` clause path is the one that matters here: a name the prelude also has
// (`Read`) must resolve to the crate's own trait in both the bound and the header.
// ---
trait De<'de> {
    fn run(&self) -> i64;
}

struct Src(i64);

impl<'de> De<'de> for Src {
    fn run(&self) -> i64 {
        self.0
    }
}

struct Opt<T> {
    v: T,
}

impl<'de, T> De<'de> for Opt<T>
where
    T: De<'de>,
{
    fn run(&self) -> i64 {
        self.v.run() + 1
    }
}

fn need<T: for<'d> De<'d>>(t: &T) -> i64 {
    t.run()
}

fn main() {
    println!("{}", need(&Opt { v: Src(4) }));
}
