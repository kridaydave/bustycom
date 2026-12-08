// 2^127 is one more than `i128` holds: rustc's `overflowing_literals`.
fn main() {
    let too_big: i128 = 170141183460469231731687303715884105728;
    println!("{}", too_big);
}
