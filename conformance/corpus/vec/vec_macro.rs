// kind = "pass"
// stdout = "3 2\n3 9\n0\n"
// exit = 0
// ---
fn main() {
    let v = vec![1, 2, 3];
    println!("{} {}", v.len(), v[1]);
    let r = vec![9; 3];
    println!("{} {}", r.len(), r[2]);
    let e: Vec<i64> = vec![];
    println!("{}", e.len());
}
