// kind = "pass"
// stdout = "9 8\n"
// exit = 0
// ---
// An indexed place has an address too: `addr_of!` bounds-checks the index the
// way a read does and answers the element's address.
use core::ptr;

fn main() {
    let values = [7u16, 8, 9];
    let last = unsafe { ptr::addr_of!(values[2]) };
    let middle = unsafe { ptr::addr_of!(values[1]) };
    let end = unsafe { *last };
    let mid = unsafe { *middle };
    println!("{} {}", end, mid);
}
