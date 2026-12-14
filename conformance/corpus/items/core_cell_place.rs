// kind = "pass"
// stdout = "9 4 4 16 0\n"
// exit = 0
//
// `core::cell` and `std::cell` are one module — `use core::cell::{…}` is the
// spelling `proc-macro2` and `syn` write — and `UnsafeCell` is the place the rest of
// the module is built on: the value and nothing else, whose `get` is the value's own
// address, so a write through it changes the cell rather than a copy. The two sizes
// are rustc's: `UnsafeCell<u8>` is the byte, `RefCell<u64>` is the eight-byte count
// and the eight-byte value.
// ---
use core::cell::{RefCell, UnsafeCell};
use core::mem::size_of;

fn main() {
    let cell = UnsafeCell::new(3u8);
    let place = cell.get();
    unsafe {
        *place = *place * 3;
    }
    print!("{} ", unsafe { *place });
    let counted = RefCell::new(4u16);
    {
        let m = counted.borrow_mut();
        print!("{} ", *m);
    }
    print!("{} ", counted.into_inner());
    print!("{} ", size_of::<RefCell<u64>>());
    println!("{}", size_of::<UnsafeCell<u64>>() - size_of::<u64>());
}
