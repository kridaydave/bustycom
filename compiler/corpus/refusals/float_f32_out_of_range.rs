// A float literal whose value does not fit the `f32` slot it landed in. rustc
// refuses these as `literal out of range`, and the range that matters is the
// type's rather than the literal's: `1e300` is a finite `f64` that narrows to an
// infinity, `3.6e38f32` is past `f32::MAX`, and `1e39 as f32` takes its type from
// the cast — while `1e39f64 as f32` is an explicit `f64` that the cast saturates
// and is accepted (`conformance/corpus/expr/float_f32_boundary.rs`).
fn main() {
    let a: f32 = 1e300;
    let b = 1e300f32;
    let c = 3.6e38f32;
    let d = 1e39 as f32;
    println!("{} {} {} {}", a, b, c, d);
}
