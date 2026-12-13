// kind = "pass"
// stdout = "(144, false)\n(200, true)\n(100, true)\n(-4, false)\n(-4, true)\n(-16, true)\n(1, true)\n(1, false)\n"
// exit = 0
//
// `overflowing_shl` and `overflowing_shr` answer the value beside the flag that the
// count asked for more than the width holds. The value is still a shift: the count
// is masked to the width, so `200u8` by eight is `200` itself and by nine is a shift
// of one. A signed receiver shifts arithmetically, which is why `-8i32` by thirty
// three is `-4` with the flag set.
// ---
fn main() {
    let byte: u8 = 200;
    println!("{:?}", byte.overflowing_shl(1));
    println!("{:?}", byte.overflowing_shl(8));
    let count: u32 = 9;
    println!("{:?}", byte.overflowing_shr(count));
    let negative: i32 = -8;
    println!("{:?}", negative.overflowing_shr(1));
    println!("{:?}", negative.overflowing_shr(33));
    println!("{:?}", negative.overflowing_shl(33));
    let one: u64 = 1;
    println!("{:?}", one.overflowing_shl(64));
    println!("{:?}", one.overflowing_shr(0));
}
