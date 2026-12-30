// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A trait's provided method called on a `&mut Self` parameter forwards that
// reference to the implementation's method: dereferencing and re-borrowing the
// receiver would mutate a copy and the second call would still see `first`.
// ---
trait Seq {
    fn next_seed<T: Copy>(&mut self, fallback: T) -> Option<T>;

    fn next<T: Copy>(&mut self, fallback: T) -> Option<T> {
        self.next_seed(fallback)
    }
}

struct S {
    first: bool,
}

impl Seq for S {
    fn next_seed<T: Copy>(&mut self, fallback: T) -> Option<T> {
        if self.first {
            self.first = false;
            Some(fallback)
        } else {
            None
        }
    }
}

fn run<V: Seq>(mut v: V) -> u64 {
    let a = v.next(7u64);
    let b = v.next(8u64);
    match (a, b) {
        (Some(x), None) => x,
        _ => 0,
    }
}

fn main() {
    println!("{}", run(S { first: true }));
}
