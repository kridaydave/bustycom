// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// moving a destructured for-loop binding into a push each turn is legal: the
// binding is fresh on the next iteration
// ---
fn main() {
    let v = vec![(1, 2), (3, 4)];
    let mut out = Vec::new();
    for (t, _) in v {
        out.push(t);
    }
    println!("{}", out.len());
}
