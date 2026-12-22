// A turbofish spelling beside the inferred one: `id::<i32>` names the instantiation
// at the path, and the position below names it for the same function written bare.
fn id<T>(x: T) -> T {
    x
}

fn main() {
    let f = id::<i32>;
    let g: fn(i32) -> i32 = id;
    println!("{} {}", f(3), g(4));
}
