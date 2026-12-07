// kind = "error"
// code = "E0283"
//
// One trait implemented for two instantiations of a generic type, called through
// the bare type name with arguments that cannot tell the impls apart.
// ---
trait Pick {
    fn pick(x: i64) -> i64;
}

struct Outer<T> {
    v: T,
}

impl Pick for Outer<i64> {
    fn pick(x: i64) -> i64 {
        11
    }
}

impl Pick for Outer<bool> {
    fn pick(x: i64) -> i64 {
        22
    }
}

fn main() {
    println!("{}", Outer::pick(0));
}
