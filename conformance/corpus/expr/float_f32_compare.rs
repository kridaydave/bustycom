// kind = "pass"
// stdout = "true false false true\ntrue true true\nfalse true false false\n"
// exit = 0
//
// An `f32` comparison is a single-precision compare. The native backend's
// `ucomiss` emitted `66 0F 2F`, which is `comisd`: the low eight bytes of each
// register compared as a `double`. Every `f32` operand had been loaded with
// `movss`, so both sides were the value's bit pattern read as a denormal
// `double` — the ordering of the raw bits, not the numbers. `-1.5f32 < 1.5f32`
// answered false and `f32::NAN == f32::NAN` answered true.
//
// The `NAN` lines are the ones a plain-value row cannot see: the same numbers
// compared as bit patterns still order the same way when both are positive, so a
// row without a negative value and without a `NaN` passes on the broken compare.
// ---
fn main() {
    let a: f32 = -1.5;
    let b: f32 = 1.5;
    println!("{} {} {} {}", a < b, a > b, a == b, a != b);
    println!("{} {} {}", b <= b, b >= b, a < 0.0);
    let n: f32 = f32::NAN;
    println!("{} {} {} {}", n == n, n != n, n > 1.0, n < 1.0);
}
