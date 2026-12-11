// kind = "pass"
// stdout = "[1, 2, 3]\n[4, 5, 6]\n[]\n[false, true]\n"
// exit = 0
// ---
fn main() {
    let mut v = vec![3, 1, 2];
    v.sort();
    println!("{:?}", v);
    let mut w: Vec<i64> = Vec::new();
    w.extend(vec![4, 5]);
    w.push(6);
    println!("{:?}", w);
    let mut e: Vec<i64> = vec![];
    e.sort();
    println!("{:?}", e);
    let mut b = vec![true, false];
    b.sort();
    println!("{:?}", b);
}
