// kind = "pass"
// stdout = "0 0 0 0\n"
// exit = 0
// ---
// An element type that owns heap memory is no obstacle to a zero-length literal,
// because there is no element to leak: `let owned: &[String] = &[];` is rustc's
// dangling-but-empty slice, and a `[String; 0]` and a `&[(String, u8)]` argument
// read the same way. The ownership rule that refuses `&[String::new()]` — a
// temporary's slot is never dropped here — has nothing to refuse at length zero.
fn len_of_pairs(xs: &[(String, u8)]) -> usize {
    xs.len()
}

fn take_nothing(xs: [String; 0]) -> usize {
    xs.len()
}

fn main() {
    let owned: &[String] = &[];
    let array: [String; 0] = [];
    println!("{} {} {} {}", owned.len(), array.len(), len_of_pairs(&[]), take_nothing([]));
}
