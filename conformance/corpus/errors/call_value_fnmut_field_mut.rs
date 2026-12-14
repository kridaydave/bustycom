// kind = "error"
// code = "E0596"
//
// A `FnMut` closure held in a field is called through a mutable borrow of the
// place it lives in, so the binding that owns that place has to be `mut`: `w` is
// what rustc refuses here, not `body`. A rule that only looks at a bare callee
// name misses this and runs the closure.
// ---
struct Wrapper<F: FnMut(i64) -> i64> {
    body: F,
}

fn main() {
    let mut n = 0;
    let w = Wrapper { body: |x: i64| {
        n += 1;
        x + n
    } };
    println!("{}", (w.body)(5));
}
