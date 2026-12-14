// kind = "pass"
// stdout = "2 1 1 9\n"
// exit = 0
// ---
// `ptr::addr_of!` is the address of a place, one field at a time: the two field
// addresses of one struct are the fields' own, and the write through
// `addr_of_mut!` lands in the field the place names.
use core::ptr;

struct Point {
    x: u32,
    y: u32,
}

fn main() {
    let mut point = Point { x: 1, y: 2 };
    let y: *const u32 = unsafe { ptr::addr_of!(point.y) };
    let x: *const u32 = unsafe { ptr::addr_of!(point.x) };
    let high = unsafe { *y };
    let low = unsafe { *x };
    let x_mut: *mut u32 = unsafe { ptr::addr_of_mut!(point.x) };
    unsafe { *x_mut = 9 };
    println!("{} {} {} {}", high, low, high - low, point.x);
}
