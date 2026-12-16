// Float arithmetic: formatting, division, comparison and the NaN that never equals itself.
fn main() {
    let a = 0.1;
    let b = 0.2;
    println!("{} {:.17}", a + b, a + b);
    println!("{} {}", 7.0 / 2.0, 1.0 / 3.0);
    println!("{} {}", 1.5_f64.floor(), 1.5_f64.ceil());
    let nan = 0.0 / 0.0;
    println!("{} {}", nan, nan == nan);
    println!("{} {}", 2.0_f64 > 1.0, -0.0 == 0.0);
    println!("{:.4}", 2.0_f64.sqrt());
}
