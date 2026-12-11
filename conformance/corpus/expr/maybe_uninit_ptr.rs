// kind = "pass"
// stdout = "41\n41\n65\n"
// exit = 0
//
// see compiler/corpus/src/bin/maybe_uninit_ptr.rs for the same program
// ---
use core::mem::MaybeUninit;
use core::ptr;
pub fn main() {
    let mut slot: MaybeUninit<u64> = MaybeUninit::uninit();
    unsafe { ptr::write(slot.as_mut_ptr(), 41u64); }
    let p = slot.as_ptr();
    println!("{}", unsafe { ptr::read(p) });
    println!("{}", unsafe { slot.assume_init() });
    let mut buf: MaybeUninit<[u8; 4]> = MaybeUninit::uninit();
    unsafe { ptr::write(buf.as_mut_ptr().cast::<u8>(), b'A'); }
    let arr = unsafe { buf.assume_init() };
    println!("{}", arr[0]);
}
