// kind = "error"
// code = "E0133"
//
// A read through a `*const dyn Trait` outside an `unsafe` block. The pointer is
// the pair and the read is still the read a raw pointer's is: the object it
// names is not borrowed, so nothing keeps the value alive and the answer is
// rustc's `E0133`, not a compile-time dereference.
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
    let p: *const dyn Trait = &value;
    let n = (*p).get();
    println!("{n}");
}
