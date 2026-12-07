fn f(n: i32) -> i32 {
    match n {
        x if x > 0 => 1,
        _ => 0,
    }
}
fn main() { println!("{}", f(1)); }
