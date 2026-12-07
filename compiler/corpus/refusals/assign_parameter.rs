// A parameter is assignable only when its pattern says `mut`: rustc's E0384.
fn f(x: i32) -> i32 {
    x = 2;
    x
}

fn main() {
    println!("{}", f(1));
}
