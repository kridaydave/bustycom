// kind = "pass"
// stdout = "3 4\n"
// exit = 0
//
// `Box<T>` as a *parameter*, at two instantiations whose pointees differ in width.
// The callee's own `Box<T>` has to settle on the pointee the argument's box names:
// `Box<a>` and `Box<b>` had no unification rule, so `unwrap(a)` was reported as
// `expected Box<{generic}>, found Box<i64>` — a type error against a type the
// program never wrote — while the return position of the same callee already
// worked.
//
// The pointees are `Copy` (`i64`, `u8`), so `*b` is an ordinary copy and the box
// still has its value when the binding goes out of scope: the release is the box's
// own `free` and nothing else. The owning instantiation is its own file, because a
// row that shares a program with an allocation can be credited for a free its
// neighbour made.
// ---
fn unwrap<T>(b: Box<T>) -> T {
    *b
}

fn main() {
    let a = Box::new(3i64);
    let b = Box::new(4u8);
    println!("{} {}", unwrap(a), unwrap(b));
}
