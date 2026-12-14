// kind = "pass"
// stdout = "7 7\n"
// exit = 0
// ---
// `addr_of!` forms no reference, so the place it names is not left borrowed: the
// write after the macro is legal and the pointer reads the new value.
use core::ptr;

fn main() {
    let mut value: u64 = 5;
    let address = unsafe { ptr::addr_of!(value) };
    value = 7;
    println!("{} {}", unsafe { *address }, value);
}
