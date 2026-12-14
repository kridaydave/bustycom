// kind = "pass"
// stdout = "20 7 40 3\n"
// exit = 0
// ---
// `addr_of!` is a pointer, not the borrow it is usually written as. Two things
// tell them apart and neither is visible in a value comparison: the result takes
// no annotation and still `add`s — a `&u32` has no `add` — and the place it named
// is not left borrowed, so the write after the macro is legal. The last line is
// the address the arithmetic computed, read back through the array itself.
use core::ptr;

fn main() {
    let values = [10u32, 20, 30, 40];
    let base: *const u32 = ptr::addr_of!(values[0]);
    let second = unsafe { base.add(1) };
    let found = unsafe { *second };

    let mut counter: u32 = 3;
    let slot = unsafe { ptr::addr_of_mut!(counter) };
    counter = 7;
    let read_back = unsafe { *slot };

    let tail: *const u32 = ptr::addr_of!(values[3]);
    println!("{} {} {} {}", found, read_back, unsafe { *tail }, counter - 4);
}
