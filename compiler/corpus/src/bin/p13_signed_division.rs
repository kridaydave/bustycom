// Division and remainder across the sign quadrants, for signed and unsigned
// divides: Rust truncates toward zero, so `-7 / 2` is `-3` and `-7 % 2` is `-1`.
fn main() {
    let pairs: i32 = 4;
    println!("{}", pairs);
    let a: i32 = -7;
    let b: i32 = 2;
    println!("{} {} {} {}", a / b, a % b, 7 / -2, 7 % -2);
    let c: i32 = -7;
    let d: i32 = -2;
    println!("{} {} {} {}", c / d, c % d, -7 / 1, -7 % 1);
    let big: i64 = 9007199254740993;
    println!("{} {}", big / 3, big % 3);
    let u: u64 = 18446744073709551615;
    println!("{} {}", u / 3, u % 3);
    let small: i8 = -128;
    println!("{} {}", small / 2, small % 3);
}
