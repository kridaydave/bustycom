// kind = "pass"
// stdout = "41 true 41 true\n"
// exit = 0
// ---
// `NonNull::from(&mut x)` holds the reference's own address, `as_ptr` hands it
// back as the `*mut T` it is, `as_ref` reads through it, `addr` is that address
// and `dangling` is a non-null address aligned for the pointee.
use core::ptr::NonNull;

fn main() {
    let mut value: u64 = 41;
    let pointer: NonNull<u64> = NonNull::from(&mut value);
    let raw: *mut u64 = pointer.as_ptr();
    let read: &u64 = unsafe { pointer.as_ref() };
    let empty: NonNull<u64> = NonNull::dangling();
    let address: core::num::NonZeroUsize = pointer.addr();
    println!("{} {} {} {}", *read, address.get() == raw.addr(), unsafe { *raw }, empty.addr().get() == core::mem::align_of::<u64>());
}
