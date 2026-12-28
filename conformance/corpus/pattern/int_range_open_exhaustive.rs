// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// ---
// An open-ended integer range pattern (`0x11_0000..`) together with the closed
// ranges below it covers the whole `u32` domain, so the match is exhaustive.
fn main() {
    let n: u32 = 0x10FFFF;
    let x = match n {
        0..=0x7F => 1,
        0x80..=0x7FF => 2,
        0x800..=0xFFFF => 3,
        0x10000..=0x10FFFF => 4,
        0x110000.. => 5,
    };
    println!("{}", x);
}
