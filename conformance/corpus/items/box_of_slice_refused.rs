// kind = "refuse"
// stdout = "16\n"
// exit = 0
// code = "BUSTY002"
// phrase = "a `Box` of a slice (`Box<[T]>`"
// ---
// A refusal rustc does NOT make. A boxed slice is two words in rustc — the data
// beside its length, so `Sink` is 16 bytes — and this build's `Box<T>` is one word
// with no allocator of its own: `size_of::<Sink>()` is **8** here, which is why the
// shape is refused where it is written rather than laid out wrong. `into_boxed_slice`,
// which is how a `Vec` becomes one, is absent for the same reason, and `memchr`'s
// `Imp::Owned(alloc::boxed::Box<[u8]>)` is the field that asks for the type.
//
// The `stdout` and `exit` lines are what rustc does with this program, and the
// printed number is the reason the refusal exists: this build prints 8.
use core::mem::size_of;

struct Sink {
    bytes: Box<[u8]>,
}

fn main() {
    println!("{}", size_of::<Sink>());
}
