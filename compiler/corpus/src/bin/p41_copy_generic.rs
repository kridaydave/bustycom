// A `Copy` impl whose parameter carries the bound is rustc's accepted program: the
// field is `T`, and `T: Copy` is the promise that makes copying it sound. The value
// must stay usable after it is handed to something that takes it by value.
struct Wrapper<T> {
    inner: T,
}

impl<T: Copy> Clone for Wrapper<T> {
    fn clone(&self) -> Wrapper<T> {
        Wrapper { inner: self.inner }
    }
}

impl<T: Copy> Copy for Wrapper<T> {}

fn take(w: Wrapper<u64>) -> u64 {
    w.inner + 1
}

fn main() {
    // The instantiation is written out: an argument that inference has not settled
    // is one this build moves rather than copies, because a bound it cannot read is
    // not a promise it can keep.
    let held: Wrapper<u64> = Wrapper { inner: 41 };
    let taken = take(held);
    // Still usable after the move `take` performed, which is what `Copy` buys.
    println!("{} {}", taken, held.inner);
    let twice = held;
    println!("{} {}", twice.inner, held.inner);
}
