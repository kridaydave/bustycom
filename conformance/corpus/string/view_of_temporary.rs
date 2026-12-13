// kind = "pass"
// stdout = "98 3 98 3\n"
// exit = 0
//
// A view of a string the statement built: the string takes a temporary place for
// the statement's length, the view is read inside that window, and the statement
// releases the buffer where it ends. Binding such a view to a `let` is rustc's
// E0716 and stays refused here, because the view would outlive what it names.
// ---
fn first(byte: u8) -> u8 {
    byte
}

fn main() {
    println!(
        "{} {} {} {}",
        String::from("abc").as_bytes()[1],
        String::from("abc").as_str().len(),
        first(String::from("abc").as_bytes()[1]),
        String::from("abc").as_bytes().len()
    );
}
