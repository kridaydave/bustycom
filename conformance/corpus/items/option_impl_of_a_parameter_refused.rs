// kind = "refuse"
// code = "BUSTY002"
// phrase = "an `Option` of `{type parameter}`"
// stdout = "5\n"
// exit = 0
//
// `impl<T: Mk> Mk for Option<T>` is refused one layer before the other containers:
// an option whose payload is still the impl's parameter is not a `Ty` this build
// can spell, so the header never reaches the container guard the vector arm
// handles. That is the same wall as `Option<T>` in a signature — `fn next_key<K>(&mut
// self) -> Result<Option<K>, Self::Error>` — and it is serde_core's largest single
// remaining group, so it wants its own unit rather than an arm bolted onto this one.
// The `stdout` line is what rustc prints.
// ---
trait Mk {
    fn mk(&self) -> i64;
}

struct Val(i64);

impl Mk for Val {
    fn mk(&self) -> i64 {
        self.0
    }
}

impl<T: Mk> Mk for Option<T> {
    fn mk(&self) -> i64 {
        5
    }
}

fn main() {
    let o = Some(Val(3));
    println!("{}", o.mk());
}
