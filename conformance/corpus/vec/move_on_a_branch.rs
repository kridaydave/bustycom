// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// A vector moved on one branch and not the other: the branch that takes it empties
// the binding it came from, so the frame frees the buffer once — through the new
// owner — and the path that returns does not free the same buffer again.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    let big = v.len() > 1;
    if big {
        let w = v;
        println!("{}", w.len());
        return;
    }
    println!("{}", v.len());
}
