// kind = "pass"
// stdout = "-1 -1 7\n"
// exit = 0
//
// serde_json's own expression. `serialize_f64` in serde_json 1.0.134 matches
// `FpCategory::Nan | FpCategory::Infinite` at src/ser.rs:157 to write `null`,
// and every crate that depends on it cannot be built while that arm is refused.
// The enum and `classify` here are this file's; the arm is the crate's.
// ---
enum FpCategory {
    Nan,
    Infinite,
    Zero,
    Subnormal,
    Normal,
}

fn classify(marker: i32) -> FpCategory {
    match marker {
        0 => FpCategory::Nan,
        1 => FpCategory::Infinite,
        2 => FpCategory::Zero,
        _ => FpCategory::Normal,
    }
}

fn write_number(marker: i32) -> i32 {
    match classify(marker) {
        FpCategory::Nan | FpCategory::Infinite => -1,
        _ => marker,
    }
}

fn main() {
    println!("{} {} {}", write_number(0), write_number(1), write_number(7));
}
