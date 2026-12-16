// A closure as a parameter, a closure that captures, and one that mutates its capture.
fn apply<F: Fn(i32) -> i32>(f: F, x: i32) -> i32 {
    f(x)
}

fn main() {
    let add = |a: i32, b: i32| a + b;
    println!("{}", add(1, 2));
    let offset = 10;
    let with_offset = |x: i32| x + offset;
    println!("{}", apply(with_offset, 5));
    let mut total = 0;
    let mut acc = |x: i32| total += x;
    acc(4);
    acc(6);
    println!("{}", total);
}
