// A binding declared `i32` given a `bool`: rustc's E0308.
fn main() {
    let x: i32 = true;
    println!("{}", x);
}
