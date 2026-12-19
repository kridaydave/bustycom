// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// `into_iter()` written *on the value* of a type that has its own `impl Iterator`,
// which is rustc's blanket `impl<I: Iterator> IntoIterator for I`: the answer is the
// iterator itself, so the loop walks exactly what `for x in c` walks.
//
// This is the shape the build answered only in the `for` lowering and not through the
// method: `proc-macro2`'s `RcVec<T>` is an `Iterator` and hands one to
// `DebugList::entries`, whose `iterable.into_iter()` was `E0599` for a program rustc
// runs. The by-name spellings are `expr/into_iter_by_trait_name_on_declared_iterator.rs`
// and `expr/into_iter_qualified_on_declared_iterator.rs`.
// ---
struct Countdown {
    n: u32,
}

impl Iterator for Countdown {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            None
        } else {
            self.n -= 1;
            Some(self.n + 1)
        }
    }
}

fn main() {
    let c = Countdown { n: 3 };
    let mut total = 0;
    for x in c.into_iter() {
        total += x;
    }
    println!("{}", total);
}
