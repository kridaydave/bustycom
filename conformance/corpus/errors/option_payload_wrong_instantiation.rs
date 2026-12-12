// kind = "error"
// code = "E0308"
//
// One template, two instantiations: `make(1i32)` answers `Option<Wrap<i32>>` and
// the body promises `Option<Wrap<i64>>`. Two instances that are one when their
// arguments agree must still be two when they do not.
// ---
struct Wrap<T> {
    v: T,
}

fn make<T>(x: T) -> Option<Wrap<T>> {
    Some(Wrap { v: x })
}

fn narrow() -> Option<Wrap<i64>> {
    make(1i32)
}

fn main() {
    let _ = narrow();
}
