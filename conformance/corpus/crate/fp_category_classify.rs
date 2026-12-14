// kind = "pass"
// stdout = "nan inf zero sub normal\ninf nan\nnull number\n"
// exit = 0
//
// serde_json's own expression. `serialize_f64` in serde_json 1.0.157 matches
// `FpCategory::Nan | FpCategory::Infinite` at src/ser.rs:157 to write `null`, and
// every crate that serialises a float cannot be built while that arm has no type.
// The enum was always pattern-matchable in this build (items/or_pattern_serde_fpcategory):
// what was missing was the *name* `core::num::FpCategory` and the `classify` that
// answers it, so the last line is the crate's arm rather than a stand-in enum.
//
// The five kinds are the five variants in rustc's order, and the line below passes a
// `core::num::FpCategory` where a `std::num::FpCategory` parameter is expected, so
// the two paths are proven to be one type rather than two that share a shape.
// ---
use core::num::FpCategory;

fn json_float(value: f64) -> &'static str {
    match value.classify() {
        FpCategory::Nan | FpCategory::Infinite => "null",
        _ => "number",
    }
}

fn label(category: std::num::FpCategory) -> &'static str {
    match category {
        FpCategory::Nan => "nan",
        FpCategory::Infinite => "inf",
        FpCategory::Zero => "zero",
        FpCategory::Subnormal => "sub",
        FpCategory::Normal => "normal",
    }
}

fn main() {
    let nan = 0.0f64 / 0.0f64;
    let inf = 1.0f64 / 0.0f64;
    println!(
        "{} {} {} {} {}",
        label(nan.classify()),
        label(inf.classify()),
        label(0.0f64.classify()),
        label(1e-310f64.classify()),
        label(1.5f64.classify())
    );
    let f32_inf = 1.0f32 / 0.0f32;
    let f32_nan = 0.0f32 / 0.0f32;
    println!("{} {}", label(f32_inf.classify()), label(f32_nan.classify()));
    println!("{} {}", json_float(nan), json_float(1.5));
}
