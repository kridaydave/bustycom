// kind = "error"
// code = "E0283"
//
// One associated constant on two impls of one generic type, read through the bare
// type name: nothing in the path settles which impl, which is rustc's E0283 rather
// than the first impl written.
// ---
trait Width {
    const N: i64;
}

struct Pair<T> {
    a: T,
}

impl Width for Pair<i64> {
    const N: i64 = 5;
}

impl Width for Pair<bool> {
    const N: i64 = 6;
}

fn main() {
    println!("{}", Pair::N);
}
