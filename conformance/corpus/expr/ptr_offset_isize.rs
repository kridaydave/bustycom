// kind = "pass"
// stdout = "0 7\n"
// exit = 0
// ---
// `ptr.offset` takes an `isize`, so a count that is not a literal is typed
// `isize` — 64 bits wide on this target. The offset is widened to i64 for the
// `getelementptr`, and widening a 64-bit value by `sext` to its own width is not
// IR LLVM will verify. The literal form is `ptr_arith`'s.
fn main() {
    let mut a = [0u8; 4];
    let n: isize = 1;
    unsafe {
        let p = a.as_mut_ptr();
        *p.offset(n) = 7;
        println!("{} {}", a[0], a[1]);
    }
}
