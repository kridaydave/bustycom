// The edges of a fixed-width integer: wrapping, checked and saturating at the bound.
fn main() {
    let max = i32::MAX;
    println!("{} {}", max, max.wrapping_add(1));
    println!("{:?} {:?}", max.checked_add(1), max.checked_add(-1));
    println!("{} {}", max.saturating_add(5), i32::MIN.saturating_sub(5));
    let small = u8::MAX;
    println!("{} {}", small.wrapping_add(1), small.saturating_add(1));
    println!("{} {}", u8::MIN, u8::BITS);
    let neg = i8::MIN;
    println!("{} {}", neg, neg.wrapping_neg());
}
