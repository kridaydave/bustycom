struct W<T> {
    v: T,
}

fn main() {
    let a = W::<i64> { v: 5 };
    let b: W<i32> = W { v: 2 };
    println!("{} {}", a.v * 2, b.v);
}
