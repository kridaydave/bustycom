// The bound measured over an aggregate rather than over one array: two fields of
// 40000 elements are 80000 to the backend, which builds one node per element of
// the whole type. Neither field alone is over the bound.
struct Pair {
    a: [i8; 40000],
    b: [i8; 40000],
}

fn take(_p: Pair) -> i64 {
    1
}

fn main() {
    println!("{}", 2);
}
