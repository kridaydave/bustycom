// The value is a temporary, so no binding carries it: the refusal comes from the
// expression whose type is 80000 elements, at the line that built it.
struct P<T> {
    a: T,
    b: T,
}

struct Q<T> {
    p: T,
}

fn take<T>(_x: T) {
    println!("t");
}

fn main() {
    take(Q { p: P { a: [0i64; 40000], b: [1i64; 40000] } });
}
