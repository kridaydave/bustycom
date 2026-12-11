// A `&mut self` method on an indexed element writes the element itself, not
// the copy an index read would make: `buf[i].write(v)` lands in `buf[i]`.
use core::mem::MaybeUninit;
pub fn main() {
    let mut buf: [MaybeUninit<u8>; 4] = [MaybeUninit::<u8>::uninit(); 4];
    buf[0].write(65u8);
    buf[2].write(67u8);
    println!("{}", unsafe { buf[0].assume_init() });
    println!("{}", unsafe { buf[2].assume_init() });
}
