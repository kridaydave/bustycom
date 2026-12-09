// `MaybeUninit<T>` is `Copy` exactly when its payload is, so an `impl Copy` for a
// struct holding `MaybeUninit<Box<u8>>` is refused: the instantiation is not
// `Copy`, and the payload that makes it so is the one that owns.
use core::mem::MaybeUninit;

struct Holder {
    cell: MaybeUninit<Box<u8>>,
}

impl Clone for Holder {
    fn clone(&self) -> Holder {
        Holder { cell: self.cell }
    }
}

impl Copy for Holder {}

fn main() {
    let h = Holder { cell: MaybeUninit::uninit() };
    let _c = h;
    println!("ok");
}
