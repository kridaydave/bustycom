// kind = "pass"
// stdout = "i8 imm None None None\ni8 ok Some(127) Some(-128) None\ni8 loc None None\ni16 imm None None\ni16 ok Some(32767)\ni32 imm None None\ni64 imm None None\ni64 ok Some(9223372036854775807) Some(-9223372036854775806)\nu8 imm None None\nu64 imm None None\n"
// exit = 0
//
// `checked_*` reads the same overflow pair `saturating_*` does, so the flag is one byte
// after the value at every width and an immediate operand must not change the answer.
// ---
fn main() {
    let max8: i8 = 127; let min8: i8 = -128;
    println!("i8 imm {:?} {:?} {:?}", max8.checked_add(1), min8.checked_sub(1), max8.checked_mul(2));
    println!("i8 ok {:?} {:?} {:?}", max8.checked_add(0), min8.checked_sub(0), min8.checked_mul(-1));
    println!("i8 loc {:?} {:?}", max8.checked_add(1i8), min8.checked_mul(-1i8));
    let max16: i16 = 32767;
    println!("i16 imm {:?} {:?}", max16.checked_add(1), max16.checked_mul(2));
    println!("i16 ok {:?}", max16.checked_add(1 - 1));
    let max32: i32 = 2147483647;
    println!("i32 imm {:?} {:?}", max32.checked_add(1), max32.checked_mul(max32));
    let max64: i64 = 9223372036854775807;
    println!("i64 imm {:?} {:?}", max64.checked_add(1), max64.checked_mul(2));
    println!("i64 ok {:?} {:?}", max64.checked_mul(1), (max64 - 1).checked_mul(-1));
    println!("u8 imm {:?} {:?}", 255u8.checked_add(1), 0u8.checked_sub(1));
    println!("u64 imm {:?} {:?}", 18446744073709551615u64.checked_add(1), 18446744073709551615u64.checked_mul(2));
}
