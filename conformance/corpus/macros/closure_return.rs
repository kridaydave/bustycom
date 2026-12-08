// kind = "pass"
// stdout = "4 9\n"
// exit = 0
//
// A closure's `-> T` is a return type, not the head of a struct literal: the brace
// after it is the body, so a parameter standing alone in it is a use and not a
// field label.
// ---
macro_rules! wrap {
    () => {
        |x: i64| -> i64 { x }
    };
}
macro_rules! twice {
    ($v:expr) => {{
        let f = wrap!();
        println!("{} {}", f($v), f($v + 5));
    }};
}
fn main() {
    let x = 4;
    twice!(x);
}
