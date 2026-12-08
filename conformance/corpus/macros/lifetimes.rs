// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// a `lifetime` fragment matches the tick and the name after it, so a rule that
// takes one is selected; the empty arm still wins for an empty call, which is
// what shows the matcher did not simply match everything
// ---
macro_rules! pick {
    ($l:lifetime) => { 1 };
    () => { 0 };
}
fn main() {
    println!("{}", pick!('static) + pick!());
}
