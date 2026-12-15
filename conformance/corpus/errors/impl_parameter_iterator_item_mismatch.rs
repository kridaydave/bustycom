// kind = "error"
// code = "E0271"
// notes = "rustc resolves the projection's item and refuses with E0271 (`expected IntoIter<u8> to be an iterator that yields i64`); this build emits the same code, naming the projection and both item types."
//
// The same promise read through a projection: the row asks `I: Iterator<Item, T>`
// (colon before `T`) where the argument is `<Vec<u8> as IntoIterator>::IntoIter` and
// the binding pins `T` to `i64`. The projection is an iterator that yields `u8`, so
// no instantiation of the row exists.
//
// This shape is why the projection bound had to be answered *and* the binding
// compared in the same unit: answering `IntoIter: Iterator` without reading
// the item binding accepts the program, and `Vec<Vec<u8>>`'s item (`Vec<u8>`,
// which no inline element type can name) is the case where a build that only
// compares what it can spell would fall back to accepting.
// ---
trait Show {
    fn s(&self) -> i64;
}

impl Show for i64 {
    fn s(&self) -> i64 {
        1
    }
}

trait Marked {
    fn m(&self) -> i64 {
        5
    }
}

struct S<I, T> {
    i: I,
    t: T,
}

impl<I, T> Marked for S<I, T>
where
    I: Iterator<Item = T>,
    T: Show,
{
}

trait Holder {
    type Out: Marked;
}

impl Holder for Vec<u8> {
    type Out = S<<Vec<u8> as IntoIterator>::IntoIter, i64>;
}

fn main() {
    println!("{}", 4 + 3);
}
