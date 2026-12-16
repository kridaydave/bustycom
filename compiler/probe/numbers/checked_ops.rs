// `checked_*` returning `Option`, matched and defaulted at the failure point.
fn main() {
    println!("{:?}", 10_i32.checked_div(2));
    println!("{:?}", 10_i32.checked_div(0));
    println!("{:?}", 4_u8.checked_mul(64));
    println!("{:?}", (-3_i32).checked_abs());
    let safe = 7_i32.checked_sub(9).unwrap_or(-1);
    println!("{safe}");
    match 100_i8.checked_add(28) {
        Some(v) => println!("{v}"),
        None => println!("overflow"),
    }
}
