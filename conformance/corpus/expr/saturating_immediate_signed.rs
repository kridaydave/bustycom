// kind = "pass"
// stdout = "i8 imm 127\ni8 imm -128\ni8 imm 127\ni8 loc 127\ni8 loc -128\ni8 loc -128\ni8 edge 127\ni8 edge -128\ni8 edge 127\ni8 edge -128\ni8 edge 127\ni8 edge -127\ni8 edge 0\ni8 edge 127\ni8 lit 127\ni8 lit -128\ni16 imm 32767\ni16 imm -32768\ni16 imm 32767\ni16 imm 32767\ni16 loc 32767\ni16 loc 32767\ni16 edge -32768\ni16 edge -32768\ni32 imm 2147483647\ni32 imm -2147483648\ni32 imm 2147483647\ni32 imm 2147483647\ni32 loc 2147483647\ni32 loc -2147483648\ni32 edge -2147483648\ni32 edge 2147483647\ni64 imm 9223372036854775807\ni64 imm -9223372036854775808\ni64 imm 9223372036854775807\ni64 imm 9223372036854775807\ni64 fits 9223372036854775807\ni64 fits -9223372036854775808\ni64 fits 9223372030926249001\ni64 edge -9223372036854775807\ni64 loc 9223372036854775807\ni64 loc -9223372036854775808\ni8 vars -128 98 102\n"
// exit = 0
//
// A `saturating_*` clamp at every signed width, with the operand written as an immediate,
// as a local and as a literal receiver.
//
// Before this fix the native lowering stored the overflow flag of a narrow pair as eight
// bytes at the pair's second field: one of those bytes landed on the variable the
// saturation read next, so `127i8.saturating_add(1)` printed `-128`. The i64 multiply had
// its own defect: it left the product in the register the flag lives in, so a product that
// fit was clamped.
// ---
fn main() {
    let max8: i8 = 127; let min8: i8 = -128;
    println!("i8 imm {}", max8.saturating_add(1));
    println!("i8 imm {}", min8.saturating_sub(1));
    println!("i8 imm {}", max8.saturating_mul(2));
    println!("i8 loc {}", max8.saturating_add(max8 - 126));
    println!("i8 loc {}", min8.saturating_sub(max8 - 126));
    println!("i8 loc {}", max8.saturating_mul(min8));
    println!("i8 edge {}", max8.saturating_add(100));
    println!("i8 edge {}", min8.saturating_add(-100));
    println!("i8 edge {}", max8.saturating_sub(-1));
    println!("i8 edge {}", min8.saturating_sub(1));
    println!("i8 edge {}", min8.saturating_mul(-1));
    println!("i8 edge {}", max8.saturating_mul(-1));
    println!("i8 edge {}", min8.saturating_mul(0));
    println!("i8 edge {}", max8.saturating_mul(1));
    println!("i8 lit {}", 100i8.saturating_add(100));
    println!("i8 lit {}", 100i8.saturating_mul(-2));
    let max16: i16 = 32767; let min16: i16 = -32768;
    println!("i16 imm {}", max16.saturating_add(1));
    println!("i16 imm {}", min16.saturating_sub(1));
    println!("i16 imm {}", max16.saturating_mul(2));
    println!("i16 imm {}", min16.saturating_mul(-1));
    println!("i16 loc {}", max16.saturating_add(1i16));
    println!("i16 loc {}", min16.saturating_mul(-1i16));
    println!("i16 edge {}", max16.saturating_mul(-2));
    println!("i16 edge {}", min16.saturating_sub(max16));
    let max32: i32 = 2147483647; let min32: i32 = -2147483648;
    println!("i32 imm {}", max32.saturating_add(1));
    println!("i32 imm {}", min32.saturating_sub(1));
    println!("i32 imm {}", max32.saturating_mul(3));
    println!("i32 imm {}", min32.saturating_mul(-1));
    println!("i32 loc {}", max32.saturating_add(1i32));
    println!("i32 loc {}", min32.saturating_sub(1i32));
    println!("i32 edge {}", min32.saturating_mul(2));
    println!("i32 edge {}", max32.saturating_sub(-1));
    let max64: i64 = 9223372036854775807; let min64: i64 = -9223372036854775808;
    println!("i64 imm {}", max64.saturating_add(1));
    println!("i64 imm {}", min64.saturating_sub(1));
    println!("i64 imm {}", max64.saturating_mul(2));
    println!("i64 imm {}", min64.saturating_mul(-1));
    println!("i64 fits {}", max64.saturating_mul(1));
    println!("i64 fits {}", min64.saturating_mul(1));
    println!("i64 fits {}", 3037000499i64.saturating_mul(3037000499i64));
    println!("i64 edge {}", (-1i64).saturating_mul(max64));
    println!("i64 loc {}", max64.saturating_mul(1i64));
    println!("i64 loc {}", min64.saturating_mul(1i64));
    let a: i8 = 100; let b: i8 = -2;
    println!("i8 vars {} {} {}", a.saturating_mul(b), a.saturating_add(b), a.saturating_sub(b));
}
