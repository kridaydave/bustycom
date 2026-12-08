// A type argument composes past the bound: every length written here is 2 or
// 40000, and the instance is 80000 elements once the argument is substituted.
struct Pair<T> {
    a: T,
    b: T,
}

fn take(_p: Pair<[i64; 40000]>) {}

fn main() {
    println!("1");
}
