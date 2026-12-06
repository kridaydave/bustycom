// One name defined twice in a crate: rustc's E0428.
fn shared() -> i32 {
    1
}

fn shared() -> i32 {
    2
}

fn main() {
    println!("{}", shared());
}
