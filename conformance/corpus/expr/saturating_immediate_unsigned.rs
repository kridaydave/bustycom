// kind = "pass"
// stdout = "u8 imm 255\nu8 imm 0\nu8 imm 255\nu8 loc 255\nu8 loc 255\nu8 edge 0\nu16 imm 65535\nu16 imm 65535\nu16 loc 1\nu32 imm 4294967295\nu32 imm 4294967295\nu32 loc 4294967295\nu64 imm 18446744073709551615\nu64 imm 18446744073709551615\nu64 fits 18446744073709551615\nu64 fits 18446744073709551615\nu64 loc 18446744073709551615\n"
// exit = 0
//
// The same matrix over the unsigned widths, where the saturation clamps to the maximum
// rather than to a sign. It held on master because the neighbour the eight-byte flag store
// reached was not read again afterwards; it is here so the unsigned half of the overflow
// pair has a case of its own.
// ---
fn main() {
    let max8: u8 = 255;
    println!("u8 imm {}", max8.saturating_add(1));
    println!("u8 imm {}", 0u8.saturating_sub(1));
    println!("u8 imm {}", max8.saturating_mul(2));
    println!("u8 loc {}", max8.saturating_add(1u8));
    println!("u8 loc {}", max8.saturating_mul(max8));
    println!("u8 edge {}", max8.saturating_mul(0));
    let max16: u16 = 65535;
    println!("u16 imm {}", max16.saturating_add(1));
    println!("u16 imm {}", max16.saturating_mul(3));
    println!("u16 loc {}", max16.saturating_sub(65534u16));
    let max32: u32 = 4294967295;
    println!("u32 imm {}", max32.saturating_add(1));
    println!("u32 imm {}", max32.saturating_mul(max32));
    println!("u32 loc {}", max32.saturating_sub(0u32));
    let max64: u64 = 18446744073709551615;
    println!("u64 imm {}", max64.saturating_add(1));
    println!("u64 imm {}", max64.saturating_mul(2));
    println!("u64 fits {}", 4294967296u64.saturating_mul(4294967296u64));
    println!("u64 fits {}", max64.saturating_mul(1));
    println!("u64 loc {}", max64.saturating_add(1u64));
}
