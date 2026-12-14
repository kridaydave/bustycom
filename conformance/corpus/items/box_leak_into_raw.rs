// kind = "pass"
// stdout = "42\n9\nheap\n"
// exit = 0
//
// The address a box holds, handed on as another type. `Box::leak` answers a
// `&'static mut` to the allocation and the binding that owned the box stops
// owning it — so the write through that reference is still there to read after
// the function that made the box has returned. A build that freed the box at the
// scope end would print whatever the allocator left in the block, and one that
// refused the call would print nothing at all.
//
// `Box::into_raw` gives the same word as a `*mut`, and `Box::from_raw` puts it
// back under an owner that frees it: `9` then outlives the statement, and the
// allocation is released once, at the end of `main`.
//
// The last line reads a `String` field through a leaked `&'static mut Payload`:
// the pointee owns a buffer, so the reference is the row that names it and the
// field is read where it lives.
// ---
struct Payload {
    text: String,
}

fn leak_through_a_scope() -> &'static mut i64 {
    let b = Box::new(41_i64);
    Box::leak(b)
}

fn main() {
    let r = leak_through_a_scope();
    *r += 1;
    println!("{}", *r);
    let p = Box::into_raw(Box::new(9_i64));
    let back = unsafe { Box::from_raw(p) };
    println!("{}", *back);
    let named = Box::new(Payload { text: String::from("heap") });
    let leaked: &'static mut Payload = Box::leak(named);
    println!("{}", leaked.text);
}
