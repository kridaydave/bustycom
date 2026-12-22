// A free function's path used as a value: bound to a local, handed to a function
// that wants a `fn` pointer, and called through the binding. rustc's bytes are
// the three answers; nothing here is a method.
fn twice(n: i32) -> i32 {
    n * 2
}

fn apply(f: fn(i32) -> i32, n: i32) -> i32 {
    f(n)
}

fn main() {
    let f = twice;
    let v: Vec<i32> = vec![1, 2, 3].iter().map(|n| f(*n)).collect();
    println!("{:?} {} {}", v, apply(twice, 5), f(7));
}
