// kind = "error"
// code = "E0277"
//
// A `?Sized` parameter relaxes the *argument's* bound, not the applied type's
// size. `Holder<T: ?Sized> { value: T }` is unsized at `dyn Greet` because the
// field is the parameter itself, so `size_of::<Holder<dyn Greet>>()` is rustc's
// E0277 for the same reason `size_of::<dyn Greet>()` is. The row beside this one
// (`unsafe/object_pointee_argument`) is the wrapper that puts the parameter
// behind a pointer and *is* sized — that pair is what the relaxation must not
// confuse.
// ---
use core::mem::size_of;

trait Greet {
    fn greet(&self) -> i64;
}

struct Holder<T: ?Sized> {
    value: T,
}

fn main() {
    println!("{}", size_of::<Holder<dyn Greet>>());
}
