// kind = "pass"
// stdout = "0 8 3 1\n128 3\n3\n"
// exit = 0
//
// `count_ones` on the unsigned widths: a zero, an all-ones byte, a nibble pattern,
// the top bit of a `u64`, a full `u128` and a `usize`. The answer is a `u32` at
// whatever width it was asked for, which the annotated binding at the end pins.
// ---
fn main() {
    let zero: u8 = 0;
    let all: u8 = 0xFF;
    let some: u32 = 0b1011_0000;
    let high: u64 = 1 << 63;
    let wide: u128 = u128::MAX;
    let word: usize = 7;
    println!("{} {} {} {}", zero.count_ones(), all.count_ones(), some.count_ones(), high.count_ones());
    println!("{} {}", wide.count_ones(), word.count_ones());
    let typed: u32 = some.count_ones();
    println!("{}", typed);
}
