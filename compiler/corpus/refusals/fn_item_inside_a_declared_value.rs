// A function item already *inside* a value of another instantiation, where the
// binding's declared type names a pointer: `let inner = make(item)` is a
// `Wrap<{fn item}>`, and rustc keeps that type and refuses the annotation —
// "fn items are distinct from fn pointers", with a cast offered as the repair.
//
// The guard for the direction the coercion must *not* take: rustc propagates an
// expected type into a call's own parameters (`fn build() -> Wrap<fn(i64) -> i64>
// { make(item) }` compiles, because `make`'s `F` is pinned to the pointer before
// the argument is checked), and it never retypes a value that already exists.
// A fix that rewrote the value in place would accept this program and hand back a
// field spelled one way holding the other.
struct Wrap<T> {
    f: T,
}

fn item(x: i64) -> i64 {
    x + 1
}

fn make<F>(f: F) -> Wrap<F> {
    Wrap { f }
}

fn main() {
    let inner = make(item);
    let w: Wrap<fn(i64) -> i64> = inner;
    println!("{}", (w.f)(2));
}
