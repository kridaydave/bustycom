// A `From` conversion that lets `?` carry one error type into another.
use std::num::ParseIntError;
#[derive(Debug)]
enum LoadError {
    Empty,
    NotANumber(ParseIntError),
}
impl From<ParseIntError> for LoadError {
    fn from(cause: ParseIntError) -> LoadError {
        LoadError::NotANumber(cause)
    }
}
fn load(text: &str) -> Result<i32, LoadError> {
    if text.is_empty() {
        return Err(LoadError::Empty);
    }
    let parsed: i32 = text.parse()?;
    Ok(parsed * 2)
}
fn main() {
    println!("{:?}", load("21"));
    println!("{:?}", load(""));
    match load("zz") {
        Ok(v) => println!("{v}"),
        Err(LoadError::Empty) => println!("empty"),
        Err(LoadError::NotANumber(cause)) => println!("bad number: {}", cause),
    }
}
