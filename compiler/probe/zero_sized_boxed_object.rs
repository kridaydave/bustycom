// A `Box<dyn Trait>` whose concrete payload has no bytes, and a move out of a box
// whose pointee has none. The allocation is zero-sized, so the box holds the alignment
// word (`0x1` at alignment 1) as its address the way rustc's `Dangling` does, and
// nothing is allocated. rustc deallocates that address with a zero-size layout, which is
// legal because a zero-size allocation needs no deallocation.
//
// This build called the C `free` through it instead:
//
//   $ valgrind ./prog
//   Invalid free() / delete / delete[] / realloc()
//   Address 0x1 is not stack'd, malloc'd or (recently) free'd
//
// SIGSEGV, exit 139, and nothing after the last line the program printed. Two places
// were the whole of it: the vtable's slot 0, whose dropper ended in an unconditional
// `free` for the concrete type no site can size, and a move out of a box, which
// released the word the box holds without asking whether a block exists. Both now ask
// the pointee's layout first, so this program exits 0 with valgrind's allocs equal to
// its frees, and the corpus case
// `conformance/corpus/box/boxed_object_over_a_zero_sized_payload.rs` holds the shape
// with a `Drop` impl on the payload and a `Small { n: u8 }` control beside it.
//
// The payload being zero-sized is the whole discriminator: `Inner { n: u8 }` in the
// same position exited 0 and matched rustc byte for byte at `6444b627`, where this
// program died, and `Option<Box<dyn Trait>>` over the same payload died the same way.
// `Box<[u8; 0]>` never crashed: it allocates a zero-byte block, which the C allocator
// answers with a real address that `free` accepts. `Vec<Box<dyn Trait>>` is refused by
// name (`BUSTY002`) rather than dying.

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
    let held: Option<Box<dyn std::error::Error>> = Some(Box::new(EmptyPayload));
    println!("held {}", held.is_some());
    let moved: Box<EmptyPayload> = Box::new(EmptyPayload);
    let value = *moved;
    println!("moved {}", std::mem::size_of_val(&value));
    println!("done");
}
