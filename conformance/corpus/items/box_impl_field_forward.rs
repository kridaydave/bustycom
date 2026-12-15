// kind = "pass"
// stdout = "142 8\n"
// exit = 0
//
// serde's exact call shape, one layer out from `box_impl_generic_pointee`: a
// **struct field** that is a `Box<T>`, reached from the struct's own impl of the
// same trait. `Serialize` for a struct calls `self.field.serialize(serializer)`, and
// for a `Box<T>` field that call has to find `impl<T: ?Sized + Serialize> Serialize
// for Box<T>` through the field's settled type — a receiver the impl's template never
// names.
//
// The three layers are what make the row able to fail: the pointee answers 41, the
// box adds 1, the wrapper adds 100, so a call that skipped either layer prints a
// number the other two cannot produce.
// ---
trait Sum {
    fn sum(&self) -> i64;
}

impl Sum for i64 {
    fn sum(&self) -> i64 {
        *self
    }
}

impl<T: ?Sized + Sum> Sum for Box<T> {
    fn sum(&self) -> i64 {
        (**self).sum() + 1
    }
}

struct Wrapper<T> {
    inner: Box<T>,
}

impl<T: Sum> Sum for Wrapper<T> {
    fn sum(&self) -> i64 {
        self.inner.sum() + 100
    }
}

fn main() {
    let w = Wrapper { inner: Box::new(41_i64) };
    println!("{} {}", w.sum(), Box::new(7_i64).sum());
}
