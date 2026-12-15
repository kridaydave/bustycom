// kind = "error"
// code = "E0277"
//
// The refusal half of the rule the two `items` cases pin. `Holder::Out: Marker` is
// asked of an impl that binds `Out` to `<Vec<i64> as IntoIterator>::IntoIter`, and
// the trait that projection names — `IntoIterator` — puts nothing on `IntoIter` but
// `Iterator` with its `Item` binding. A widened bound-check that answered any
// projection whose carrier implements the declaring trait, without reading what the
// declaration actually wrote, would accept this program.
//
// rustc refuses it as `the trait bound IntoIter<i64>: Marker is not satisfied`,
// because it normalises the projection and finds no impl of `Marker` for the
// iterator; this build reaches the same answer from the declaration, having no row
// for the iterator type.
// ---
trait Marker {
    fn m(&self) -> i64;
}

struct M;

impl Marker for M {
    fn m(&self) -> i64 {
        5
    }
}

trait Holder {
    type Out: Marker;
    fn out_of(self) -> Self::Out;
}

impl Holder for Vec<i64> {
    type Out = <Vec<i64> as IntoIterator>::IntoIter;
    fn out_of(self) -> Self::Out {
        self.into_iter()
    }
}

fn main() {
    println!("{}", M.m());
}
