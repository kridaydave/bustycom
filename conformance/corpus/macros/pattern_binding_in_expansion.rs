// kind = "pass"
// stdout = "1 2\n9\n"
// exit = 0
//
// A `let` whose binding is a pattern, written in a `macro_rules!` transcriber:
// rustc renames the names such a pattern binds by hygiene, so the caller's `x`
// survives, and so does this build — the pattern is rewritten name by name and
// every use of a renamed name with it.
// ---
macro_rules! pair {
    () => {
        let [x, y] = [1i64, 2];
        println!("{} {}", x, y);
    };
}

fn main() {
    let x = 9i64;
    pair!();
    println!("{}", x);
}
