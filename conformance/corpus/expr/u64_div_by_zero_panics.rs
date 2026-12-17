// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// The unsigned division is the same check at another width: `udiv` has no
// overflow case, so the zero divisor is the whole guard.
// ---
fn main() {
    println!("before");
    let mut i = 0u64;
    while i < 1 {
        let b = i;
        println!("{}", 1u64 / b);
        i = i + 1;
    }
}
