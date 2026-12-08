// kind = "pass"
// stdout = "1\n2\n"
// exit = 0
//
// A `Box<T>` written in a `let` annotation: the name is the language's, so an
// annotation binds it exactly as a signature does.
// ---
struct N {
    id: i64,
}

fn main() {
    let b: Box<i64> = Box::new(1i64);
    println!("{}", *b);
    let n: Box<N> = Box::new(N { id: 2 });
    println!("{}", n.id);
}
