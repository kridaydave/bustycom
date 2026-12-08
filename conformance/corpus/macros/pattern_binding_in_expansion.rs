// kind = "refuse"
// code = "BUSTY002"
// stdout = "1 2\n9\n"
// exit = 0
//
// A `let` whose binding is a pattern, written in a `macro_rules!` transcriber.
// rustc renames the names the pattern binds by hygiene, so the caller's `x`
// survives; this build renames the names a transcriber binds but cannot rewrite a
// pattern's, so it refuses the shape by name rather than let the expansion capture
// the caller's binding.
// ---
macro_rules! pair {
    () => {
        let [x, y] = [1i64, 2];
        println!("{x} {y}");
    };
}

fn main() {
    let x = 9i64;
    pair!();
    println!("{x}");
}
