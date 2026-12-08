// kind = "pass"
// stdout = "6\n5\n"
// exit = 0
//
// A capture taken before its variable's type is settled is laid out at the width
// the creating body settles it to, not at the fallback width of the reading.
// ---
fn takes(x: i64) -> i64 {
    x + 1
}

fn main() {
    let n = 5;
    let f = || n;
    println!("{}", takes(n));
    println!("{}", f());
}
