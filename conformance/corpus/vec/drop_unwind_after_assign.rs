// kind = "pass"
// stdout = "1\n"
// exit = 101
//
// A reassignment copies the vector's three words and leaves the binding it
// overwrote holding a stale copy, so the value the binding owns afterwards is the
// only one the unwind releases.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    let mut w: Vec<i64> = Vec::new();
    w.push(2);
    v = w;
    println!("{}", v.len());
    panic!("after assign");
}
