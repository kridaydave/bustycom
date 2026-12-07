// Every comparison operator, on integers, floats and booleans.
fn main() {
    let a: i32 = 3;
    let b: i32 = 5;
    println!("{} {} {} {} {} {}", a == b, a != b, a < b, a <= b, a > b, a >= b);
    let u: u8 = 250;
    println!("{} {}", u > 200, u == 250);
    let x: f64 = 2.5;
    let y: f64 = 2.5;
    println!("{} {} {} {}", x == y, x != y, x < y, x >= y);
    let t: bool = true;
    let f: bool = false;
    println!("{} {} {}", t == f, t != f, t < f);
    println!("{} {}", (a < b) == true, false == (a >= b));
}
