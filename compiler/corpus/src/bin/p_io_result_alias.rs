// `std::io::Result<T>` is a public type alias for the prelude `Result` with the io
// `Error` fixed as its error type: a signature names it without importing the enum.
fn bump(n: std::io::Result<i64>) -> std::io::Result<i64> {
    match n {
        Ok(v) => Ok(v + 1i64),
        Err(e) => Err(e),
    }
}

fn main() {
    match bump(Ok(41i64)) {
        Ok(v) => println!("{}", v),
        Err(_) => println!("error"),
    }
    match bump(Ok(9i64)) {
        Ok(v) => println!("{}", v),
        Err(_) => println!("error"),
    }
}
