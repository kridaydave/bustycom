// kind = "pass"
// stdout = "1 4 8\n250 250\n7\n"
// exit = 0
//
// `Saturating<T>` promoted in place: the type exists now, so the question this case
// asks changed from "is the name refused" to "is the wrapper rustc's". It is a tuple
// struct over its integer — `Saturating<u8>`/`<u32>`/`<u64>` are 1/4/8 bytes — the
// value is read through `.0`, and a blanket `impl<T: Readable> Readable for
// Saturating<T>` reaches that field, which is the one shape `serde_core` needs
// (`impl<T: Serialize> Serialize for Saturating<T>` reads `self.0`). The last line
// passes a `std::num::Saturating` where a `core::num::Saturating` is expected, so the
// two paths are proven to be one type.
//
// What this case no longer covers, on purpose: the saturating arithmetic. `Add`/`Sub`
// on the wrapper are not declared, so `Saturating(250u8) + Saturating(10u8)` is an
// ordinary `E0369` rather than a refusal this corpus can pin — the operator wall moved
// from the type to dispatch on an instantiated generic, and a `refuse` row cannot
// state a structural error rustc does not make.
// ---
use std::num::Saturating;

trait Readable {
    fn read(&self) -> u8;
}

impl Readable for u8 {
    fn read(&self) -> u8 {
        *self
    }
}

impl<T: Readable> Readable for Saturating<T> {
    fn read(&self) -> u8 {
        self.0.read()
    }
}

fn take_core_spelling(value: core::num::Saturating<u16>) -> u16 {
    value.0
}

fn main() {
    println!("{} {} {}", core::mem::size_of::<Saturating<u8>>(), core::mem::size_of::<Saturating<u32>>(), core::mem::size_of::<Saturating<u64>>());
    let a = Saturating(250u8);
    println!("{} {}", a.0, a.read());
    println!("{}", take_core_spelling(Saturating(7u16)));
}
