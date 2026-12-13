// kind = "pass"
// stdout = "3\n0\n"
// exit = 0
//
// An `Option` is an `IntoIterator` of zero or one item, so rustc walks it in a
// `for` head: `Some(x)` yields once, `None` yields nothing and the body never
// runs. Both loops below print what rustc prints.
// ---
fn main() {
    let some = Some(3);
    let mut total = 0;
    for x in some {
        total += x;
    }
    println!("{}", total);
    let none: Option<u32> = None;
    let mut seen = 0;
    for y in none {
        seen += y;
    }
    println!("{}", seen);
}
