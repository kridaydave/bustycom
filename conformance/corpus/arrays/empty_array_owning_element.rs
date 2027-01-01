// kind = "pass"
// stdout = "0 0 0 0\n"
// exit = 0
// ---
// An element type that owns heap memory is no obstacle to a zero-length literal:
// `let owned: &[String] = &[];` is rustc's dangling-but-empty slice, and a
// `[String; 0]` and a `&[(String, u8)]` argument read the same way. The slot a
// non-empty literal takes is released at the end of its statement, so
// `&[String::new()]` is taken too and there is nothing special to say at length
// zero.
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
