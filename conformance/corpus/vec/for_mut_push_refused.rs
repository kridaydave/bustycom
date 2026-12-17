// kind = "error"
// code = "E0499"
//
// A `push` to a vector a live `for` is walking through `&mut v`: the loop holds an
// exclusive borrow, so the call is a second mutable borrow of the same vector and
// rustc refuses it with E0499 — and without the check the `push` moves the buffer
// the walk is writing into. E0502 is the shape a shared walk gets (`for x in &v`);
// the sentence here names the borrow the loop already holds, as rustc's does.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    let mut total = 0;
    for x in &mut v {
        v.push(2);
        *x = 0;
        total = total + *x;
    }
    println!("{}", total);
}
