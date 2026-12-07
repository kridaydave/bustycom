// kind = "pass"
// stdout = "107\n"
// exit = 0
//
// An associated function reached through a bare generic type path, where the type
// carries a field that is itself an instantiation.
// ---
struct Inner<T> {
    v: T,
}

struct Outer<T> {
    i: Inner<T>,
}

impl Outer<i64> {
    fn wrap(v: i64) -> i64 {
        v + 100
    }
}

fn main() {
    println!("{}", Outer::wrap(7));
}
