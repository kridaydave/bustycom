// kind = "pass"
// stdout = "[1, 2, 3]\n[]\n[\"a\", \"b\"]\n[42]\n[true, false]\n"
// exit = 0
// ---
fn main() {
    let v = vec![1, 2, 3];
    println!("{:?}", v);
    let e: Vec<i64> = vec![];
    println!("{:?}", e);
    let s = vec!["a", "b"];
    println!("{:?}", s);
    let one = vec![42];
    println!("{:?}", one);
    let b = vec![true, false];
    println!("{:?}", b);
}
