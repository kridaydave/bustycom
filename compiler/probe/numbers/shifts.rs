// Shifts: left, arithmetic right, and a shift by a computed amount.
fn main() {
    let one = 1_i32;
    println!("{} {}", one << 3, one << 31);
    let neg = -64_i32;
    println!("{} {}", neg >> 2, neg << 1);
    let amount = 2_u32;
    println!("{} {}", 5_u8 << amount, 255_u8 >> amount);
    println!("{} {}", 1_u64 << 40, (1_u64 << 40) >> 40);
}
