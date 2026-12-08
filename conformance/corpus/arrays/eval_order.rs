// kind = "pass"
// stdout = "val\nidx\n7\n"
// exit = 0
// ---
// An indexed assignment evaluates its value before the place it writes, so the
// value's line comes first. Lowering the index first would print "idx" then
// "val" — the same final element, the other order.
fn idx() -> usize {
    println!("idx");
    1
}

fn val() -> i32 {
    println!("val");
    7
}

fn main() {
    let mut a = [0; 3];
    a[idx()] = val();
    println!("{}", a[1]);
}
