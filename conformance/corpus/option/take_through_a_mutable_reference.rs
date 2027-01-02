// kind = "pass"
// stdout = "0 true 0\n"
// exit = 0
//
// `Option::take` on an expression whose type is already `&mut Option<..>` — a
// call returning the borrow — must pass that reference to `core::mem::replace`.
// Wrapping it in a temporary slot borrows the reference word instead, so
// `replace` reads the pointer as the option and the returned `Vec` is garbage.
// ---
fn slot<'a>(o: &'a mut Option<Vec<String>>) -> &'a mut Option<Vec<String>> {
    o
}

fn main() {
    let mut o: Option<Vec<String>> = Some(Vec::new());
    let v = slot(&mut o).take().unwrap();
    let first = v.len();
    let empty = o.is_none();
    let second = o.take().map(|v| v.len()).unwrap_or(0);
    println!("{} {} {}", first, empty, second);
}
