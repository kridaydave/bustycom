// kind = "pass"
// stdout = "3 2\n3\n7\n"
// exit = 0
//
// A closure parameter's type is not a parameter list: the comma in `Pair<i64, i64>`
// and the comma in a `-> Pair<i64, i64>` return type are type syntax, so the
// parameter stays bound for the body and its type keeps its names.
// ---
struct Pair<T, U> {
    a: T,
    b: U,
}
macro_rules! show {
    () => {{
        let f = |x: i64| -> Pair<i64, i64> { Pair { a: x, b: 2 } };
        let q = f(3);
        println!("{} {}", q.a, q.b);
        let g = |p: Pair<i64, i64>| p.a;
        println!("{}", g(q));
    }};
}
fn main() {
    let x = 7;
    show!();
    println!("{}", x);
}
