// kind = "pass"
// stdout = "object empty\nobject dropped\noption true\noption dropped\nholder 7 empty\nholder dropped\ndisplay empty display\ndisplay glue ran\ndisplay dropped\ncontrol small 4\ncontrol dropped\nmoved 0\nmoved dropped\ndone\n"
// exit = 0
//
// A `Box<dyn Trait>` whose concrete payload has no bytes. The allocation is
// zero-sized, so the box holds the alignment word — `0x1` at alignment 1 — as its
// address the way rustc's `Dangling` does, and nothing is allocated. rustc
// deallocates that address with a zero-size layout, which is legal because a
// zero-size allocation needs no deallocation. This build called the C `free`
// through it instead.
//
// Two places were the whole of it, and they are the only two that know a box's
// concrete payload size. The vtable's slot 0 — the dropper for the concrete type,
// the one entry that can see a trait object's size — ended in an unconditional
// `free`, so every trait object over a zero-sized payload died at drop:
// `Box<dyn Error>`, `Box<dyn Debug>`, `Box<dyn Display>`, a `Box<dyn Error + Send
// + Sync>`, and an `Option<Box<dyn Error>>`, which reaches the same slot through
// its payload's own address. And a move out of a box released the word the box
// holds, which for a zero-sized pointee is that same alignment word.
//
// Each container is dropped inside its own block with a line printed after it, so
// a release that crashes cannot hide behind the program's exit. The control is the
// same `Box<dyn Error>` over `Small { n: u8 }`, which has one byte to free and
// exited 0 before the fix — the payload's size is the entire discriminator. The
// `EmptyDisplay` payload owns a `Drop` impl, so a release that skipped the whole
// slot rather than only its `free` prints no glue line, and the last block moves
// the zero-sized value out of its box rather than dropping the box itself.
// ---
use std::error::Error;
use std::fmt;

struct EmptyError;

impl fmt::Debug for EmptyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "empty")
    }
}

impl fmt::Display for EmptyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "empty")
    }
}

impl Error for EmptyError {}

struct EmptyDisplay;

impl fmt::Display for EmptyDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "empty display")
    }
}

impl Drop for EmptyDisplay {
    fn drop(&mut self) {
        println!("display glue ran");
    }
}

struct Small {
    n: u8,
}

impl fmt::Debug for Small {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "small {}", self.n)
    }
}

impl fmt::Display for Small {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "small {}", self.n)
    }
}

impl Error for Small {}

struct Holder {
    tag: i64,
    inner: Box<dyn Error>,
}

fn main() {
    {
        let boxed: Box<dyn Error> = Box::new(EmptyError);
        println!("object {}", boxed);
    }
    println!("object dropped");
    {
        let option: Option<Box<dyn Error>> = Some(Box::new(EmptyError));
        println!("option {}", option.is_some());
    }
    println!("option dropped");
    {
        let holder = Holder { tag: 7, inner: Box::new(EmptyError) };
        let inner: &Box<dyn Error> = &holder.inner;
        println!("holder {} {}", holder.tag, inner);
    }
    println!("holder dropped");
    {
        let boxed: Box<dyn fmt::Display> = Box::new(EmptyDisplay);
        println!("display {}", boxed);
    }
    println!("display dropped");
    {
        let control: Box<dyn Error> = Box::new(Small { n: 4 });
        println!("control {}", control);
    }
    println!("control dropped");
    {
        let moved: Box<EmptyError> = Box::new(EmptyError);
        let value = *moved;
        println!("moved {}", std::mem::size_of_val(&value));
    }
    println!("moved dropped");
    println!("done");
}
