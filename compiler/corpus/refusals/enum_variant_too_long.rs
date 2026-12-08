// A variant constructor is a call, and a generic variant's payloads are only as
// long as the argument makes them: `E<T>` sums nothing at its definition, and the
// instance built here is 80000 elements.
enum E<T> {
    V(T, T),
}

fn main() {
    let _e = E::V([0i64; 40000], [1i64; 40000]);
    println!("1");
}
