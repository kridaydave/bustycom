// kind = "error"
// code = "E0109"
//
// The same turbofish read as a method call's receiver: `f::<u8>.count_ones()`. A
// receiver is read as a value before any method is looked up, at a door of its own
// beside the value arm, the place walk and the formatting argument — and that door
// never asked the rule, so this compiled and printed `2` where rustc refuses it.
// ---
fn main() {
    let f = 3u32;
    println!("{}", f::<u8>.count_ones());
}
