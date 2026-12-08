// kind = "pass"
// stdout = "1\n"
// exit = 101
// ---
// An inclusive subslice end at the type's maximum: stepping it would wrap to 0
// and slip past the range check, so both compilers must panic instead.
fn main() {
    let a = [1, 2, 3];
    let s = &a;
    println!("{}", s[0]);
    let end = 18446744073709551615usize;
    let r = &s[0..=end];
    // The length is printed, not the first element: an end that wrapped would
    // give an empty slice and panic on the index instead, which looks the same
    // from outside.
    println!("{}", r.len());
}
