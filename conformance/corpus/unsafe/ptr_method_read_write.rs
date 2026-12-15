// kind = "pass"
// stdout = "5 9\n"
// exit = 0
// ---
// `p.read()` and `p.write(v)` are the same read and write the free functions
// are, spelled on the pointer; the `*const` receiver is read-only, so the write
// goes through the `*mut` one.
fn main() {
    let value: u64 = 5;
    let read = unsafe { (&value as *const u64).read() };
    let mut target: u64 = 0;
    unsafe { (&mut target as *mut u64).write(9u64) };
    println!("{} {}", read, target);
}
