// kind = "refuse"
// stdout = "2\n"
// exit = 0
// code = "BUSTY002"
// phrase = "a `Box` of a slice (`Box<[T]>`"
// ---
// A refusal rustc does NOT make: a boxed slice is two words in rustc — the data
// beside its length — and this build's `Box<T>` is one word with no allocator of
// its own, so a `Box<[T]>` written anywhere is refused where it is written rather
// than laid out at 8. `memchr`'s `Imp::Owned(alloc::boxed::Box<[u8]>)` is the field
// that asks; `into_boxed_slice`, which is how a `Vec` becomes one, is absent for the
// same reason.
//
// The `stdout` and `exit` lines are what rustc does with this program.
struct Sink {
    bytes: Box<[u8]>,
}

fn main() {
    let data: &[u8] = b"hi";
    println!("{}", data.len());
}
