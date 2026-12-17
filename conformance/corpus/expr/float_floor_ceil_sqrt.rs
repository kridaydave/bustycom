// kind = "pass"
// stdout = "1 2\n-2 -1\n1.4142135623730951 3\n2.0000000000000004\n1 2\n-2 -1\ntrue\nNaN NaN NaN\ninf inf inf\n-0\nNaN\n1\n"
// exit = 0
//
// `f32::floor` / `ceil` / `sqrt`: the builtin float table carried the bit reads
// — `to_bits`, `abs`, `classify`, `is_nan`, `is_finite` — and not one arithmetic
// name, so `1.5_f64.floor()` was `BUSTY002 a float method this build does not
// implement (\`floor\`)`. The three are LLVM's own intrinsics (`llvm.floor`,
// `llvm.ceil`, `llvm.sqrt`) at the value's width, each the IEEE-754 answer
// exactly, so the backend hands them to libc's own entry point (`floor`,
// `ceil`, `sqrt`, and the `f`-suffixed `f32` pair) and nothing is re-derived.
//
// Every line is a value whose answer differs from its neighbour's: `-1.5` and
// `1.5` separate truncation from rounding, `NaN` and an infinity separate a
// pass-through from a comparison, `-0.0` under `ceil` keeps its sign, and a
// negative root is the `NaN` rustc answers rather than a panic. `1.4142135…`
// squared back is `2.0000000000000004`, which is the answer only an exact
// correctly-rounded root produces. The `f32` line is compared by its bits
// because the digits of an `f32` are what rustc versions print differently, and
// the last line is the receiver behind a reference.
// ---
fn main() {
    println!("{} {}", 1.5_f64.floor(), 1.5_f64.ceil());
    println!("{} {}", (-1.5_f64).floor(), (-1.5_f64).ceil());
    println!("{} {}", 2.0_f64.sqrt(), 9.0_f64.sqrt());
    println!("{}", 2.0_f64.sqrt() * 2.0_f64.sqrt());
    println!("{} {}", 1.5_f32.floor(), 1.5_f32.ceil());
    println!("{} {}", (-1.5_f32).floor(), (-1.5_f32).ceil());
    println!("{}", 2.0_f32.sqrt().to_bits() == 0x3fb5_04f3_u32);
    let nan = f64::NAN;
    println!("{} {} {}", nan.floor(), nan.ceil(), nan.sqrt());
    let inf = f64::INFINITY;
    println!("{} {} {}", inf.floor(), inf.ceil(), inf.sqrt());
    println!("{}", (-0.0_f64).ceil());
    println!("{}", (-4.0_f64).sqrt());
    let borrow = 1.7_f64;
    let r: &f64 = &borrow;
    println!("{}", r.floor());
}
