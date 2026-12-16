// kind = "pass"
// stdout = "out 5\n"
// exit = 0
//
// Moving a boxed field out of a struct is a partial move in rustc: the parent's
// glue must not release that field afterwards. The read takes the box and the slot
// it came from is zeroed, so the release that walks the parent at the end of its
// scope finds a word naming no block and frees nothing.
// ---
struct Holder {
    b: Box<i64>,
}

fn main() {
    let h = Holder { b: Box::new(5) };
    let out = h.b;
    println!("out {}", *out);
}
