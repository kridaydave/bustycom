// kind = "pass"
// stdout = "255\n"
// exit = 0
//
// `std::u8::MAX` is the same constant as `core::u8::MAX`: rustc's `std` carries each
// primitive's module as a re-export of core's, so one declaration answers both
// spellings rather than two copies of the constants.
// ---
fn main() {
    let max: u8 = std::u8::MAX;
    println!("{}", max);
}
