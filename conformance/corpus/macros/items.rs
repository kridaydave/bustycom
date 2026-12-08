// kind = "pass"
// stdout = "11\n"
// exit = 0
//
// an item-level macro whose arm writes a function, called by the name the
// matcher bound
// ---
// An item-level invocation: the arm writes a function, and `$name:ident`
// becomes its name, so the names are the ones the program calls.
macro_rules! constant {
    ($name:ident, $value:expr) => { fn $name() -> i64 { $value } };
}
constant!(five, 5);
constant!(six, 6);
fn main() {
    println!("{}", five() + six());
}
