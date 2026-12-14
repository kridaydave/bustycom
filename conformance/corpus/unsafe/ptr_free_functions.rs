// kind = "pass"
// stdout = "111 222 6\n"
// exit = 0
// ---
// `ptr::read`, `ptr::write` and `ptr::copy_nonoverlapping` are the deref, the
// store and the block copy: each reads or writes the referent itself, so the
// plain reads beside them see every value.
use core::ptr;

fn main() {
    let source: u64 = 111;
    let read = unsafe { ptr::read(&source as *const u64) };
    let mut target: u64 = 0;
    unsafe { ptr::write(&mut target as *mut u64, 222u64) };
    let from = [1u8, 2, 3];
    let mut to = [0u8; 3];
    unsafe { ptr::copy_nonoverlapping(from.as_ptr(), to.as_mut_ptr(), 3) };
    println!("{} {} {}", read, target, to[0] + to[1] + to[2]);
}
