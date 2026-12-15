// kind = "pass"
// stdout = "true true false true true\n"
// exit = 0
// ---
// `ptr::null` is the zero address and `is_null` is that address against zero;
// `ptr::eq` is the address against the address, so a pointer equals itself and
// a null pointer is not equal to a live one.
use core::ptr;

fn main() {
    let null: *const u64 = ptr::null();
    let null_mut: *mut u64 = ptr::null_mut();
    let value: u64 = 5;
    let live: *const u64 = &value;
    println!("{} {} {} {} {}", null.is_null(), null_mut.is_null(), live.is_null(), ptr::eq(live, &value as *const u64), !ptr::eq(live, null));
}
