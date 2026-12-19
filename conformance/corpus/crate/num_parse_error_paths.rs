// kind = "pass"
// stdout = "number too large to fit in target type\ninvalid float literal\n"
// exit = 0
//
// The two integer and float parse errors at `std::num`, the spelling rustc
// re-exports them at. `std::str::ParseIntError` and `core::num::ParseIntError`
// already answered; `std::num` is the third path and the one `csv` writes.
// ---
fn main() {
    let big: Result<u8, std::num::ParseIntError> = "999".parse();
    match big {
        Ok(value) => println!("{}", value),
        Err(error) => println!("{}", error),
    }
    let text: Result<f32, std::num::ParseFloatError> = "abc".parse();
    match text {
        Ok(value) => println!("{}", value),
        Err(error) => println!("{}", error),
    }
}
