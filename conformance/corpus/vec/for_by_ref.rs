// kind = "pass"
// stdout = "6\n3\n"
// exit = 0
//
// `for x in &v` borrows: the vector is still usable after the loop, which is what
// separates it from the by-value form.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    v.push(3);
    let mut total = 0;
    for x in &v {
        total = total + x;
    }
    println!("{}", total);
    println!("{}", v.len());
}
