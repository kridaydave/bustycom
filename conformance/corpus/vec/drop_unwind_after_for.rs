// kind = "pass"
// stdout = "1\n2\n"
// exit = 101
//
// A by-value `for` over a vector takes its buffer, and the binding keeps only a
// stale copy of the three words. A panic after the loop must not release those
// words a second time: the frame's unwind trusts the same move record the frame's
// return does, so the loop's release is the only one.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    for x in v {
        println!("{}", x);
    }
    panic!("after loop");
}
