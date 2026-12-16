// A reference coerced to a raw pointer, then read and written through it.
fn read_raw(pointer: *const i32) -> i32 {
    unsafe { *pointer }
}
fn main() {
    let n = 41;
    let shared = &n;
    let pointer: *const i32 = shared;
    println!("{}", read_raw(pointer));
    let mut slot = 10;
    let writable: *mut i32 = &mut slot;
    unsafe {
        *writable += 5;
    }
    println!("{slot} {}", read_raw(&slot));
}
