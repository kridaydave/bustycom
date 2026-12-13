// kind = "pass"
// stdout = "8 1 31 128\n1\n"
// exit = 0
//
// `count_ones` on a signed receiver counts the bits of its two's-complement value,
// so `-1i8` is eight ones and `i64::MIN` is a single bit. The count is masked to the
// receiver's width before it is taken, which is why `-1i8` is 8 and not 64.
// ---
fn main() {
    let minus_one: i8 = -1;
    let lowest: i64 = i64::MIN;
    let small: i32 = -2;
    let wide: i128 = -1;
    println!("{} {} {} {}", minus_one.count_ones(), lowest.count_ones(), small.count_ones(), wide.count_ones());
    let typed: u32 = lowest.count_ones();
    println!("{}", typed);
}
