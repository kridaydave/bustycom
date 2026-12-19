// kind = "pass"
// stdout = "boom 42 16\n"
// exit = 0
//
// `ptr::addr_of!` of a place whose type is `Box<dyn Error + Send + Sync>` — the
// field of a struct, with a `u64` after it so a pointer of the wrong width reads
// the wrong byte. anyhow's `object_ref` and `object_downcast` take exactly this
// address (`anyhow-1.0.105/src/error.rs:761` and `:807`) and were refused with
// `addr_of!` of a place whose type is `Box<dyn Error + Send + Sync>`.
//
// An address of a place is one word whatever the place holds: the value is two
// words and the pointer is to the place, not the object type behind it. This
// build asked the *element* question instead — what bytes a sequence lays down —
// and an owning object has no element there, because a copy of one would be two
// owners. Nothing is copied through an address, so the place's own rule is what
// it now asks, and the pointer it builds is one word: the gap printed here is 16
// (rustc's width of the fat value in the slot) and the `u64` beside it reads 42.
// ---
use std::error::Error;
use std::fmt;
use std::ptr;

#[derive(Debug)]
struct Boom;

impl fmt::Display for Boom {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("boom")
    }
}

impl Error for Boom {}

struct Impl {
    object: Box<dyn Error + Send + Sync>,
    later: u64,
}

fn main() {
    let holder = Impl { object: Box::new(Boom), later: 42 };
    let place = ptr::addr_of!(holder.object);
    let later = ptr::addr_of!(holder.later);
    let back: &Box<dyn Error + Send + Sync> = unsafe { &*place };
    let gap = later as usize - place as usize;
    println!("{} {} {}", back, unsafe { *later }, gap);
}
