// kind = "error"
// code = "E0277"
//
// A trait object written where a type parameter keeps rustc's implicit `Sized`:
// `Wrap<dyn Greet>` has no size to store, which is E0277 at the argument. The
// `?Sized` slot is the one place an object type may be an argument, and the row
// beside this one (`unsafe/object_pointee_argument`) is that spelling.
// ---
trait Greet {
    fn greet(&self) -> i64;
}

struct Wrap<T> {
    value: T,
}

fn take(wrapped: Wrap<dyn Greet>) -> i64 {
    wrapped.value.greet()
}

fn main() {
    println!("{}", 0);
}
