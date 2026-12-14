// kind = "pass"
// stdout = "len 2\n"
// exit = 101
//
// An insert one past the length is out of bounds: the length itself is the
// appendable index, anything above it panics before the buffer grows, and the
// process exits 101 as rustc's does. `busty_panic_index` is the symbol this case
// exists for — the statements around it only print the length, so no other
// indexing can supply it.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    println!("len {}", v.len());
    v.insert(3, 9);
    println!("unreachable");
}
