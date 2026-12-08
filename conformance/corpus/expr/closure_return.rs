// kind = "pass"
// stdout = "7\n60\n"
// exit = 0
//
// `return` inside a closure whose return type nothing declared: the tail settles
// the type the early return has to have.
// ---
fn main() {
    let n = 4;
    let f = |x: i64| {
        if x > 10 {
            return x * 2;
        }
        x + n
    };
    println!("{}", f(3));
    println!("{}", f(30));
}
