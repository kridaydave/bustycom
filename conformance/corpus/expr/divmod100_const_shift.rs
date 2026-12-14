// kind = "pass"
// stdout = "0 0\n99 99\n2 50\n0 99\n"
// exit = 0
// ---
// itoa's `divmod100` divides by a constant by multiplying: `const SIG: u32 = (1
// << EXP) / 100 + 1; let div = (value * SIG) >> EXP;`, then the remainder as
// `value - div * 100`, answered as a pair. The reciprocal is computed in a
// constant with a shift and an integer division, and the product-shift at the
// call site is the division — an optimisation every integer formatter in the
// ecosystem carries.
fn divmod100(value: u32) -> (u32, u32) {
    debug_assert!(value < 10_000);
    const EXP: u32 = 19;
    const SIG: u32 = (1 << EXP) / 100 + 1;
    let div = (value * SIG) >> EXP;
    let rem = value - div * 100;
    (div, rem)
}

fn main() {
    let (a, b) = divmod100(0);
    println!("{} {}", a, b);
    let (a, b) = divmod100(9999);
    println!("{} {}", a, b);
    let (a, b) = divmod100(250);
    println!("{} {}", a, b);
    let (a, b) = divmod100(99);
    println!("{} {}", a, b);
}
