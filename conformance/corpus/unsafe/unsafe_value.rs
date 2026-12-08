// kind = "pass"
// stdout = "5 9\n"
// exit = 0
// ---
// An `unsafe` block is a scope, not a value of its own: what it evaluates is its
// body's value, expected type and all.
fn nine() -> u8 {
    unsafe { 9 }
}

fn main() {
    let v: u8 = 5;
    let p: *const u8 = &v as *const u8;
    let x: u8 = unsafe { *p };
    println!("{} {}", x, nine());
}
