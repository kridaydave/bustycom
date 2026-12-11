// kind = "pass"
// stdout = "small=9\n999\n77\n255\n"
// exit = 0
//
// Integer `try_into` in its chain forms, range-checked at the target width the
// position names: a miss is the `Err`, `unwrap`/`expect` hand back the payload,
// and `unwrap_or` answers its default.
// ---
pub fn main() {
    let small: u8 = 300u32.try_into().unwrap_or(9);
    println!("small={}", small);
    let s: u32 = 999;
    let back: u16 = s.try_into().expect("fits");
    println!("{}", back);
    let neg: i32 = -5i32;
    let as_u: u32 = neg.try_into().unwrap_or(77);
    println!("{}", as_u);
    let byte: u8 = (255u16).try_into().unwrap();
    println!("{}", byte);
}
