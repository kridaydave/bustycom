// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
// `h.as_ptr()` is a call, so the pointer is a value rather than a place: rustc
// gives it a temporary of the statement and borrows the field inside the pointee.
struct Slot {
    text: String,
}

struct Holder(*const Slot);

impl Holder {
    fn as_ptr(self) -> *const Slot {
        self.0
    }
}

fn main() {
    let s = Slot { text: String::from("hi") };
    let h = Holder(&s);
    let q = unsafe { &(*h.as_ptr()).text };
    println!("{}", q.len());
}
