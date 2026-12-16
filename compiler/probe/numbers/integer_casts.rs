// `as` between integer widths: truncation, sign extension and a float cast.
fn main() {
    let big = 300_i32;
    println!("{} {}", big as u8, big as i8);
    let neg = -1_i8;
    println!("{} {}", neg as u8, neg as i32);
    let f = 3.9_f64;
    println!("{} {}", f as i32, f as i64);
    let n = 65_u8;
    println!("{} {}", n as i32, n.wrapping_add(200) as i32);
    println!("{} {}", u32::MAX as u64, i64::MIN as f64);
}
