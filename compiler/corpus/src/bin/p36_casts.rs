// The `as` matrix a real crate writes: between integer widths, a reference through
// a raw pointer and back to an integer, and a `bool` widened.
fn main() {
    let small: i8 = 1;
    let wide = small as i64;
    let narrow = 1000i64 as i32 as u8;
    let v: u8 = 7;
    let p = &v as *const u8;
    let address = p as usize;
    let back = address as *const u8;
    let one = true as u8;
    println!("{} {} {} {} {}", wide, narrow, unsafe { *back }, if address > 0 { 1 } else { 0 }, one);
}
