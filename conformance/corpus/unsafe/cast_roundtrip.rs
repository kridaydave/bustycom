// kind = "pass"
// stdout = "7 7 1\n"
// exit = 0
// ---
// `&x as *const T as usize as *const T`: the address survives every conversion
// because a pointer and an integer are both one word here.
fn main() {
    let v: u8 = 7;
    let p = &v as *const u8;
    let address = p as usize;
    let back = address as *const u8;
    println!("{} {} {}", unsafe { *back }, unsafe { *p }, if address > 0 { 1 } else { 0 });
}
