// `!a` and `-a` have their operand's type, so the type the value is bound to is
// the operand's too. Without that, a shift under the operator settles its literal
// on the `i32` fallback and every binding below reads `E0308` where rustc reads the
// `1` as the width the program asked for. A shift's own count stays any integer
// type, which is the rule this must not widen.
struct Masks {
    bits: u32,
}

fn main() {
    let m: u16 = 5;
    println!("{}", m & !(1 << 1));
    let w: u32 = 0;
    println!("{}", w | !(1 << 3));
    let q: u64 = !(1 << 40);
    println!("{}", q);
    let s: i16 = -(1 << 2);
    println!("{}", s);
    let mut masks = Masks { bits: 0 };
    masks.bits |= !(1 << 5);
    println!("{}", masks.bits);
    let shifted = !(1 << 1);
    println!("{}", shifted);
    let by_a_name = 3u32;
    let n: u32 = 1 << by_a_name;
    println!("{}", n);
}
