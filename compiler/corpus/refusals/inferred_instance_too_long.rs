// An inferred instance writes no type at all: inference settles the arguments at
// the construction, and the instance is 80000 elements once it has them.
struct Pair<T> {
    a: T,
    b: T,
}

fn main() {
    let _x = Pair { a: [0i64; 40000], b: [1i64; 40000] };
    println!("1");
}
