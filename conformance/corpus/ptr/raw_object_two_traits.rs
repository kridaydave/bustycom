// kind = "error"
// code = "E0606"
//
// `p as *const dyn U` where `p: *const dyn T` and the same value implements both:
// a cast cannot rewrite the table it carries, so rustc refuses it and asks for
// the address to be taken again through the value. Two words may not become
// another two words.
// ---
trait T {
    fn get(&self) -> i32;
}

trait U {}

struct Thing(i32);

impl T for Thing {
    fn get(&self) -> i32 {
        self.0
    }
}

impl U for Thing {}

fn main() {
    let value = Thing(7);
    let p: *const dyn T = &value;
    let q = p as *const dyn U;
    println!("{:?}", q as *const u8);
}
