// kind = "pass"
// stdout = "5\n4294967287\n18446742974197923839\n-4\n4294967263\n-3\n"
// exit = 0
//
// `!a` and `-a` have their operand's type, so the type the value is bound to is
// the operand's too. Without that, a shift under the operator settles its literal
// on the `i32` fallback and the binding reads `E0308 expected u16, found i32` where
// rustc reads the `1` as the `u16` the program asked for. A shift's own count stays
// any integer type, which is the rule this case must not widen.
// ---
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
}
