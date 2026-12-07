// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// one statement call that expands to two `let` statements, and an optional
// trailing comma
// ---
// A statement expansion that is several statements, with a trailing comma in the
// invocation matched by a `$(,)?` repetition.
macro_rules! bind_pair {
    ($($name:ident = $value:expr),* $(,)?) => { $(let $name = $value;)* };
}
fn main() {
    bind_pair!(a = 2, b = 3,);
    println!("{}", a * b);
}
