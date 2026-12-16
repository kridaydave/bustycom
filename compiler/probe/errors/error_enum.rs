// A custom error type with `Display`, printed through `{}` and matched by variant.
use std::fmt;
#[derive(Debug, PartialEq)]
enum Failure {
    Missing(&'static str),
    TooLarge(usize, usize),
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Missing(name) => write!(f, "missing {name}"),
            Failure::TooLarge(got, limit) => write!(f, "{got} exceeds {limit}"),
        }
    }
}
fn check(name: &'static str, size: usize, limit: usize) -> Result<(), Failure> {
    if name.is_empty() {
        return Err(Failure::Missing("name"));
    }
    if size > limit {
        return Err(Failure::TooLarge(size, limit));
    }
    Ok(())
}
fn main() {
    println!("{:?}", check("a", 1, 4));
    println!("{}", check("a", 9, 4).unwrap_err());
    println!("{:?}", check("", 1, 4));
    match check("b", 2, 4) {
        Ok(()) => println!("ok"),
        Err(e) => println!("{e}"),
    }
}
