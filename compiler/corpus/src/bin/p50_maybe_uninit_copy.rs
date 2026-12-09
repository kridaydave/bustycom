// `MaybeUninit<T>` is `Copy` when its payload is, which is itoa's `Buffer` field
// (`[MaybeUninit<u8>; 40]`) and the reason its `impl Copy for Buffer` was `E0204`.
// A struct holding one copies twice, a pair of them copies as one value, and the
// payload a `MaybeUninit` in a local holds is read back through `assume_init`.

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

struct Pair {
    left: MaybeUninit<u16>,
    right: MaybeUninit<u16>,
}

impl Clone for Pair {
    fn clone(&self) -> Pair {
        Pair { left: self.left, right: self.right }
    }
}

impl Copy for Pair {}

fn main() {
    let s = Slot { cell: MaybeUninit::uninit() };
    let a = s;
    let b = s;
    let _ = (a, b);
    println!("{}", size_of::<Slot>());

    let p = Pair { left: MaybeUninit::uninit(), right: MaybeUninit::uninit() };
    let q = p;
    let r = p;
    let _ = (q, r);
    println!("{}", size_of::<Pair>());

    let mut cell: MaybeUninit<u8> = MaybeUninit::uninit();
    cell.write(7u8);
    println!("{}", unsafe { cell.assume_init() });
}
