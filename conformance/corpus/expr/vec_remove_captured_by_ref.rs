// kind = "pass"
// stdout = "[2, 3]\n"
// exit = 0
// ---
fn main() {
    let mut v = vec![1, 2, 3];
    let mut f = |x: usize| {
        v.remove(x);
    };
    f(0);
    println!("{:?}", v);
}
