// kind = "pass"
// stdout = "false true true\n"
// exit = 0
//
// The byte-wide half of the slice comparison, with a signed element: `i8` is one byte,
// so `len` bytes is the whole answer and `-1` is `ff`. It is here so the width rule
// cannot quietly narrow to `u8`: equal bytes are equal elements for either signedness,
// and unequal bytes are unequal, which is what rustc's `PartialEq for [i8]` says.
// ---
fn main() {
    let a = [-1i8, 2];
    let b = [-1i8, 3];
    let c = [-1i8, 2];
    println!("{} {} {}", &a[..] == &b[..], &a[..] == &c[..], &a[..] != &b[..]);
}
