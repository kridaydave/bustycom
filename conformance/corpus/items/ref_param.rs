// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// A borrow of an instantiation passed to a written `&Wrap<i64>` parameter: the
// reference to the open application and the reference to the instantiation are one
// type.
// ---
struct Wrap<T> {
    v: T,
}

fn read(w: &Wrap<i64>) -> i64 {
    w.v
}

fn main() {
    let w: Wrap<i64> = Wrap { v: 42 };
    println!("{}", read(&w));
}
