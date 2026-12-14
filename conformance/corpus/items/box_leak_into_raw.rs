// kind = "pass"
// stdout = "42\n9\nheap\n"
// exit = 0
//
// The address a box holds, handed on as another type. `Box::leak` answers a
// `&mut` to the allocation and the binding that owned the box stops owning it —
// so a write through that reference after the box's own scope has ended is still
// there to read. A build that freed the box at the scope end would print whatever
// the allocator left in the block, and one that refused the call would print
// nothing at all.
//
// `Box::into_raw` gives the same word as a `*mut`, and `Box::from_raw` puts it
// back under an owner that frees it: `9` outlives the statement, and the
// allocation is released once, at the end of `main`.
//
// The last line reads a `String` field through a leaked box of a struct: the
// pointee owns a buffer, so the reference is the row that names it and the field
// is read where it lives.
// ---
struct Payload {
    text: String,
}

fn main() {
    let r = {
        let b = Box::new(41_i64);
        Box::leak(b)
    };
    *r += 1;
    println!("{}", *r);
    let p = Box::into_raw(Box::new(9_i64));
    let back = unsafe { Box::from_raw(p) };
    println!("{}", *back);
    let leaked = {
        let named = Box::new(Payload { text: String::from("heap") });
        Box::leak(named)
    };
    println!("{}", leaked.text);
}
