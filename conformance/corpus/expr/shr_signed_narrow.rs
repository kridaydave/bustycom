// kind = "pass"
// stdout = "i8 -4 i16 -4 i32 -4 i64 -4 i128 -4\ni8 >>= -2\ni32 >>= -16\n-1 -1 -1\n100 2147483644\ncast -4\n"
// exit = 0
//
// A signed right shift keeps its sign at every width below 128.
//
// The narrow integer is held zero-extended in a 64-bit register, and the
// arithmetic shift was applied to that value, so -8i8 unchanged by one came back
// as 124: a logical shift wearing an arithmetic opcode's name. The same one-line
// cause made i16 and i32 wrong, compound assignment included, while i64, i128
// and the unsigned types were right, because those are the widths where nothing
// is extended. Expected lines are rustc 1.99.0's own output for this file.
//
// This case guards the NATIVE x64 backend, which is where the defect lived: the
// LLVM arm lowers the same IR correctly, so the case is not about the source
// language but about the arm that was wrong.
//
// Two neighbours are deliberately not covered here, because they are different
// decisions: a shift count at or past the width (rustc in a debug build panics,
// this build masks the count, which is what rustc release does — filed with the
// overflow-checks question), and casts (a cast carries no bug of its own: the
// cast case below is wrong only because its result is an i8).
// ---
fn main() {
    let a: i8 = -8;
    let b: i16 = -8;
    let c: i32 = -8;
    let d: i64 = -8;
    let e: i128 = -8;
    println!("i8 {} i16 {} i32 {} i64 {} i128 {}", a >> 1, b >> 1, c >> 1, d >> 1, e >> 1);

    let mut f: i8 = -8;
    f >>= 2;
    let mut g: i32 = -128;
    g >>= 3;
    println!("i8 >>= {}", f);
    println!("i32 >>= {}", g);

    let h: i8 = -1;
    let i: i16 = -1;
    let j: i32 = -1;
    println!("{} {} {}", h >> 7, i >> 15, j >> 31);

    let k: u8 = 200;
    let l: u32 = 4294967288;
    println!("{} {}", k >> 1, l >> 1);

    let wide: i64 = -8;
    let narrow: i8 = wide as i8;
    println!("cast {}", narrow >> 1);
}
