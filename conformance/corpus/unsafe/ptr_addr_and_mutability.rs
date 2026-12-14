// kind = "pass"
// stdout = "true true 9\n"
// exit = 0
// ---
// `addr` is the pointer's own word as a `usize`, and `cast_const`/`cast_mut`
// rename the pointee without moving the word: the renames name the address the
// `&mut` does, and a write through the `*mut` one lands in the referent.
fn main() {
    let mut value: u64 = 8;
    let mutable: *mut u64 = &mut value;
    let shared: *const u64 = mutable.cast_const();
    let again: *mut u64 = shared.cast_mut();
    unsafe { *again = 9 };
    println!("{} {} {}", shared.addr() == (&value as *const u64).addr(), again.addr() == shared.addr(), value);
}
