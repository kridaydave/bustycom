// kind = "error"
// code = "E0596"
//
// `b` is the element `iter()` hands the loop, and the walk borrows the sequence
// immutably, so a write through the binding is refused with rustc's code rather
// than written into a copy. The loop's second binding is the one name in this build
// that may be dereferenced without an address behind it; the rule that keeps it
// honest is that nothing can be written through it.
// ---
fn main() {
    let s = "ab";
    for (_i, b) in s.as_bytes().iter().enumerate() {
        let m = &mut *b;
        *m = 3;
    }
}
