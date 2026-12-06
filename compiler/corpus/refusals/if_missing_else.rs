// An `if` with no `else` whose `then` arm has a value: rustc's E0317.
fn f(n: i32) -> i32 {
    if n > 0 {
        1
    }
}

fn main() {
    println!("{}", f(1));
}
