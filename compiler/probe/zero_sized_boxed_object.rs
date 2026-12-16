// A `Box<dyn Trait>` whose concrete payload has no bytes: the allocation is zero-sized,
// so the pointer is the dangling one (`0x1` at alignment 1), and rustc deallocates it
// with a zero-size layout, which is legal for that address.
//
// This build calls the C `free` through it instead, so the drop crashes:
//
//   $ valgrind ./prog
//   Invalid free() / delete / delete[] / realloc()
//   Address 0x1 is not stack'd, malloc'd or (recently) free'd
//
// SIGSEGV, exit 139, and nothing after the last line the program printed. The payload
// being zero-sized is the whole discriminator: the same program with `Inner { n: u8 }`
// exits 0 and prints what rustc prints. `Option<Box<dyn Trait>>` over the same payload
// crashes the same way, and the corpus case that covers the option of a boxed object
// (`option/option_of_a_boxed_object_dropped_with_its_container.rs`) holds a `String`
// payload, which is why 2000 rows call this green.
//
// Standing, not new: `bustc` at `44d0edb9` and at `55e44268` crash identically. Adjacent
// to #1161, which fixed the drop of a two-word boxed object under a container; the cause
// here is the zero-size layout and not the tag.

use std::fmt;

struct EmptyPayload;

impl fmt::Debug for EmptyPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "empty")
    }
}

impl fmt::Display for EmptyPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "empty")
    }
}

impl std::error::Error for EmptyPayload {}

fn main() {
    let boxed: Box<dyn std::error::Error> = Box::new(EmptyPayload);
    println!("made {}", boxed);
}
