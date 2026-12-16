// A reference coerced to a raw pointer and read back through it.
fn read_raw(pointer: *const i32) -> i32 {
    unsafe { *pointer }
}
fn main() {
    let n = 41;
    let shared = &n;
    let pointer: *const i32 = shared;
    println!("{} {}", read_raw(pointer), unsafe { *pointer } + 1);
    let m = 7;
    let direct = &m as *const i32;
    println!("{}", read_raw(direct));
    let mut slot = 10;
    let writable: *mut i32 = &mut slot;
    unsafe {
        *writable += 5;
    }
    println!("{slot}");
}
