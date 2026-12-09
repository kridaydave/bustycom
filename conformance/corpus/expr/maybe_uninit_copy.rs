// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `MaybeUninit<T>` is `Copy` when its payload is: the prelude declares the impl
// with that bound, the way core does. A struct holding one is therefore copyable,
// and moving it twice is a copy rather than a move.
// ---
use core::mem::{size_of, MaybeUninit};

struct Slot {
    cell: MaybeUninit<u8>,
}

impl Clone for Slot {
    fn clone(&self) -> Slot {
        Slot { cell: self.cell }
    }
}

impl Copy for Slot {}

fn main() {
    let s = Slot { cell: MaybeUninit::uninit() };
    let a = s;
    let b = s;
    let _ = (a, b);
    println!("{}", size_of::<Slot>());
}
