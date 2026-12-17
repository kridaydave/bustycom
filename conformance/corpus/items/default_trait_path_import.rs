// kind = "pass"
// stdout = "0 7\n"
// exit = 0
// notes = "`core::default::Default` is importable as a path: rustc declares `Default` in `core::default`, so `use core::default::Default;` and `impl Default for S` name one trait."
// ---
//
// `core::default` is a module with exactly one item in rustc, and a crate that
// writes the item's full path is asking for the module to exist. The two prints
// are the derived answer for a scalar and the written one for a struct, so a build
// that bound the import to some other trait would print a different second number.
pub use core::default::Default;

struct Gauge {
    level: u8,
}

impl Default for Gauge {
    fn default() -> Gauge {
        Gauge { level: 7 }
    }
}

fn main() {
    let raw: u32 = Default::default();
    let gauge: Gauge = Gauge::default();
    println!("{raw} {}", gauge.level);
}
