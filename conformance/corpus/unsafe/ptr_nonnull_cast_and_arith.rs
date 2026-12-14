// kind = "pass"
// stdout = "11 11 2\n"
// exit = 0
// ---
// `NonNull::cast` renames the pointee without moving the address, and `add`,
// `sub` and `offset` move it by whole elements of the pointee: from the first
// of three `u32`s, one on is the second, two on is the third, and two back is
// the first again.
use core::ptr::NonNull;

fn main() {
    let values = [11u32, 22, 33];
    let first: NonNull<u32> = NonNull::from(&values[0]);
    let second = unsafe { first.add(1) };
    let third = unsafe { first.offset(2) };
    let back = unsafe { third.sub(2) };
    let bytes: NonNull<u8> = second.cast();
    let third_value = unsafe { *third.as_ptr() };
    let second_value = unsafe { *second.as_ptr() };
    let first_value = unsafe { *back.as_ptr() };
    let byte_value = unsafe { *bytes.as_ptr() };
    println!("{} {} {}", third_value - second_value, second_value - first_value, byte_value / 11);
}
