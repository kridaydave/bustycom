// Integer `try_into` in its chain forms: the plain `Result`, `unwrap`,
// `expect` and `unwrap_or`, each range-checked at the target width the
// position names.
pub fn main() {
    let small: u8 = 300u32.try_into().unwrap_or(9);
    println!("small={}", small);
    let s: u32 = 999;
    let back: u16 = s.try_into().expect("fits");
    println!("{}", back);
    let neg: i32 = -5i32;
    let as_u: u32 = neg.try_into().unwrap_or(77);
    println!("{}", as_u);
    let big: u64 = 999u32.try_into().unwrap();
    println!("{}", big);
    let byte: u8 = (255u16).try_into().unwrap();
    println!("{}", byte);
}
