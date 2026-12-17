// kind = "pass"
// stdout = "4 1\n24 8\n4 4\ntrue\ntrue\n"
// exit = 0
//
// An array behind one reference, which is the shape that used to stop the build
// outright: `&[u8; 4]` decodes to the fat `&[u8]`, and the pointee table has no
// row for a slice, so `size_of_val` raised `BUSTY001` on a program rustc runs.
// The answer is the length word times the element's size, and `align_of_val` is
// the element's alignment.
//
// The third line pins what makes that arithmetic checkable: the slice form and
// the array form answer the same number for the same four bytes. The last two
// lines compare the same reference against a constant, so a build that answered
// with the width of the two-word reference itself would print `16` there.
// ---
use core::mem::{align_of_val, size_of, size_of_val};

fn main() {
    let bytes: [u8; 4] = [1, 2, 3, 4];
    let words: [u64; 3] = [1, 2, 3];
    println!("{} {}", size_of_val(&bytes), align_of_val(&bytes));
    println!("{} {}", size_of_val(&words), align_of_val(&words));
    println!("{} {}", size_of_val(&bytes), size_of::<[u8; 4]>());
    let view: &[u8] = &bytes;
    println!("{}", size_of_val(view) == size_of_val(&bytes));
    println!("{}", size_of_val(&words) == size_of::<[u64; 3]>());
}
