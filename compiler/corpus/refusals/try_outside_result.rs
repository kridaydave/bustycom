// `?` in a function that returns something that is not a `Result`: rustc's E0277.
use std::result::Result;

fn unwrap_here(value: Result<i32, i32>) -> i32 {
    value?
}

fn main() {
    println!("{}", unwrap_here(Result::Ok(1)));
}
