// The same instance written as a body annotation: this one is the checker's
// substitution, not a signature's, and it is where the annotation is read.
struct Pair<T> {
    a: T,
    b: T,
}

fn main() {
    let _x: Pair<[i64; 40000]> = Pair { a: [0; 40000], b: [1; 40000] };
    println!("1");
}
