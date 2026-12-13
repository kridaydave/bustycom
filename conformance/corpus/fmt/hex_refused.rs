// kind = "pass"
// stdout = "ff\n255\n"
// exit = 0
//
// `{:x}` on an integer: the digits of the value in radix sixteen, which this
// build refused by name until the placeholder's spec reached the runtime leaf
// that prints it. The case stayed at this path — a corpus case is compared as a
// path, so a promotion is the same file changing its verdict, never a rename —
// and it now pins rustc's bytes for the radix and for the plain form beside it.
// ---
fn main() {
    println!("{:x}", 255);
    println!("{}", 255);
}
