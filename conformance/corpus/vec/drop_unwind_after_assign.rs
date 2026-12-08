// kind = "pass"
// stdout = "1\n"
// exit = 101
//
// A reassignment copies the vector's three words and leaves the source binding
// holding a stale copy of them, so exactly one buffer exists and exactly one owner.
// What this pins is that the frame does not free both: the exit status and the
// stdout are the same whether the unwind frees the right one, but a second free of
// the stale copy aborts, which is not 101.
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
