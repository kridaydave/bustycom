// A write to a vector a live shared borrow covers. The borrow promises the buffer
// stays readable where it is and `push` can move it, which is rustc's E0502; the
// conflict is decided by the borrow's last use, so the write is refused here and a
// write after the borrow has been read for the last time is not (`p48_ref_to_array`).
fn main() {
    let mut v: Vec<i64> = vec![1];
    let r = &v;
    v.push(2);
    println!("{:?}", r);
}
