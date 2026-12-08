// kind = "pass"
// stdout = "7\n2\n"
// exit = 0
//
// A closure's return type is inferred from its tail, and the tail is what the
// creating body settles at its own end: an annotated use site and a FnOnce
// bound that returns i64 both reach the same inference variable, so the closure
// is not left at the fallback width.
// ---
fn once<F: FnOnce() -> i64>(f: F) -> i64 {
    f()
}

fn main() {
    let h = || 7;
    let x: i64 = h();
    println!("{}", x);
    let g = || 2;
    println!("{}", once(g));
}
