// kind = "pass"
// stdout = "16 4 30\n2 20\n"
// exit = 0
// ---
// The row that was the refusal. `Box<[T]>` was refused by name at `8a02694`
// (`BUSTY002`) because this build's `Box<T>` was one word where rustc's boxed slice
// is two — the block's address beside its length — so `Sink` was laid out at 8 on
// the tree that refused nothing. It is now `Ty::BoxSlice`, laid out at rustc's 16,
// built from a borrowed slice by one `Box::from`, and released exactly once.
//
// Both halves of the type are read here rather than inferred: `size_of::<Sink>()`
// is the width, and the length is a `len()` read out of the second word of the
// value it holds — a program that touched only the first word would print the
// right answer over a wrong layout. The subslice exercise the same two words
// through a borrow of the box's contents, which must not free anything: the box
// owns the block and the borrow does not.
use core::mem::size_of;

struct Sink {
    bytes: Box<[u8]>,
}

fn main() {
    let bytes: &[u8] = &[10u8, 20, 30, 40];
    let sink = Sink { bytes: Box::from(bytes) };
    println!("{} {} {}", size_of::<Sink>(), sink.bytes.len(), sink.bytes[2]);
    let view: &[u8] = &sink.bytes[1..3];
    println!("{} {}", view.len(), view[0]);
}
