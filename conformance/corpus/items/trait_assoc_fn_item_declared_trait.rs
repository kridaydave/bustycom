// kind = "pass"
// stdout = "4 14\n"
// exit = 0
// ---
// The rule is about trait items, not about `Into`: this crate declares `Maker`
// itself, and both of its members are values. `make` is an associated function
// with no receiver, so the binding's `fn(u8) -> Meter` is what says `Self` is
// `Meter`; `twice` is a method, so its item takes the receiver the declaration
// wrote and the binding spells that receiver as the first parameter. Neither is a
// conversion, and both print numbers their bodies computed.
trait Maker {
    fn make(v: u8) -> Self;
    fn twice(self) -> u64;
}

struct Meter(u64);

impl Maker for Meter {
    fn make(v: u8) -> Meter {
        Meter(v as u64)
    }
    fn twice(self) -> u64 {
        self.0 * 2
    }
}

fn main() {
    let make: fn(u8) -> Meter = Maker::make;
    let twice: fn(Meter) -> u64 = Maker::twice;
    println!("{} {}", make(4).0, twice(Meter(7)));
}
