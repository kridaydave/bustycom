// kind = "pass"
// stdout = "subnormal\ntrue\ntrue\n"
// exit = 0
//
// `core::num::FpCategory`: the five classes a float falls into, in rustc's order
// and with rustc's `Copy`, `Clone`, `PartialEq`, `Eq` and `Debug`. The wall was the
// import at `serde_json/src/ser.rs:11` — `core::num` ships as a module and
// `FpCategory` was not in it.
//
// The type is the whole model, and that is the honest part: what produces one is
// not built. rustc's `f32::classify`/`f64::classify` answer a category, and this
// build's float methods are `to_bits` and `abs` — `classify` is refused by name
// where it is written ("a float method this build does not implement"), so a
// program can name the type, match a value, compare two and print one, and cannot
// derive one from a float. The `std::num` spelling is the same type, re-exported,
// which is why `std::num::FpCategory::Zero` and `FpCategory::Zero` compare
// equal.
//
// `serde_json`'s own use site is not this one: it matches `FpCategory::Nan |
// FpCategory::Infinite`, and a `|` pattern is refused by name in this build
// (`serde_json/src/ser.rs:157`), so that line is a wall of its own behind this
// name.
// ---
use core::num::FpCategory;

fn main() {
    let c: FpCategory = FpCategory::Subnormal;
    match c {
        FpCategory::Nan => println!("nan"),
        FpCategory::Infinite => println!("infinite"),
        FpCategory::Zero => println!("zero"),
        FpCategory::Subnormal => println!("subnormal"),
        FpCategory::Normal => println!("normal"),
    }
    println!("{}", c == FpCategory::Subnormal);
    println!("{}", std::num::FpCategory::Zero == FpCategory::Zero);
}
