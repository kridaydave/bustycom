// kind = "error"
// code = "E0308"
//
// `&Thing` where a `*mut dyn Trait` is wanted. The pair is the same pair, but a
// shared borrow may not become a pointer that writes: rustc refuses the coercion
// with `E0308`, and the opposite pairing — an accepted `&Thing` widening to a
// `*mut` — is a write through a value that promised none.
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

fn main() {
    let value = Thing(7);
    let a = &value;
    let p: *mut dyn Trait = a;
    println!("{}", unsafe { (*p).get() });
}
