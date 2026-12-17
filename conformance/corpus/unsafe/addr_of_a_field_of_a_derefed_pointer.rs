// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
// `addr_of!` of a field of a dereferenced pointer: the same place the borrow of
// that field names, taken as its address rather than as a reference.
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
    let q = unsafe { std::ptr::addr_of!((*h.as_ptr()).text) };
    println!("{}", unsafe { &*q }.len());
}
