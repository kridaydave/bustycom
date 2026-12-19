// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A `*mut dyn Trait` struct field, initialised from `&mut value`: the field is
// the pair, the coercion is the borrow's address beside `Thing`'s table, and a
// read through the field dispatches on that table.
//
// This compiled and segfaulted before the pair was two words everywhere: the
// field was the reference spelling, the coercion wrote a table the reader never
// read, and the process died in the call instead of printing. A wrong acceptance
// is worse than the refusal it replaced.
// ---
trait Trait {
    fn get(&self) -> i32;
}

struct Thing(i32);

impl Trait for Thing {
    fn get(&self) -> i32 {
        self.0
    }
}

struct Holder {
    p: *mut dyn Trait,
}

fn main() {
    let mut value = Thing(7);
    let h = Holder { p: &mut value };
    let n = unsafe { (*h.p).get() };
    println!("{n}");
}
