// kind = "pass"
// stdout = "255\n-8\n1295\n0\n-128\n7\n340282366920938463463374607431768211455\n-170141183460469231731687303715884105728\ntrue true true true true\n255\nok 42\nerr\n-7\n511\n"
// exit = 0
//
// `<integer>::from_str_radix`, the associated function `csv` calls:
// `src/deserializer.rs`, `deserialize_int!` reads a `0x`-prefixed field as
// `<$inttype>::from_str_radix(digits, 16)` and every other field through
// `field.parse()`, and the two answers are one `Result<$inttype, ParseIntError>`.
//
// The body is one digit loop in the prelude and one thin judgement of the magnitude
// against each width's own limits, so what the rows pin is that the judgement is the
// width's and not a `u64`'s:
//
//   - a radix above ten reads letters in either case (`ff`, `zz` at 36, an `u128`
//     of sixteen `f`s, `[u8::MAX]`'s own hex rendered by `format!`);
//   - the sign splits the limits: `-128i8` is a value and `128i8` is not, `-1000`
//     in binary is `-8`, and an unsigned width refuses a `-` while `+7` is a
//     number there;
//   - `i128::MIN`'s magnitude is one past `i128::MAX`'s, which is the row a
//     single pair of limits cannot answer;
//   - a byte that is not a digit of the radix (`g` at 16), an empty string, a
//     magnitude past the width and a space between digits are all `Err`, and the
//     `Err` arm is matched rather than unwrapped, which is the shape `csv` writes;
//   - `core::num::ParseIntError` is the error's path in rustc and the one this case
//     names, so the annotation is part of the contract.
// ---
fn main() {
    println!("{}", u32::from_str_radix("ff", 16).unwrap());
    println!("{}", i64::from_str_radix("-1000", 2).unwrap());
    println!("{}", u64::from_str_radix("zz", 36).unwrap());
    println!("{}", u8::from_str_radix("0", 10).unwrap());
    println!("{}", i8::from_str_radix("-128", 10).unwrap());
    println!("{}", u16::from_str_radix("+7", 10).unwrap());
    println!("{}", u128::from_str_radix("ffffffffffffffffffffffffffffffff", 16).unwrap());
    println!("{}", i128::from_str_radix("-170141183460469231731687303715884105728", 10).unwrap());
    println!(
        "{} {} {} {} {}",
        u8::from_str_radix("g", 16).is_err(),
        u8::from_str_radix("", 10).is_err(),
        u8::from_str_radix("-1", 10).is_err(),
        u8::from_str_radix("256", 10).is_err(),
        i8::from_str_radix("128", 10).is_err()
    );
    let digits = format!("{:x}", 255u8);
    println!("{}", u16::from_str_radix(digits.as_str(), 16).unwrap());
    let parsed: Result<u32, core::num::ParseIntError> = u32::from_str_radix("42", 10);
    match parsed {
        Ok(value) => println!("ok {}", value),
        Err(_) => println!("err"),
    }
    match u32::from_str_radix("4 2", 10) {
        Ok(value) => println!("ok {}", value),
        Err(_) => println!("err"),
    }
    println!("{}", isize::from_str_radix("-7", 8).unwrap());
    println!("{}", usize::from_str_radix("777", 8).unwrap());
}
