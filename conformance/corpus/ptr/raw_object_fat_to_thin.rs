// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// `p as *const u8` where `p: *const dyn Trait`: rustc's fat-to-thin cast keeps
// the data word and discards the table, so the address is the object's own.
//
// A two-word pointer read as one word is a wrong address rather than a
// diagnostic, which is why the cast is pinned by address and not by a program
// that merely compiles: `q == &value as *const Thing as *const u8` is true only
// if the first word of the pair is the value's address.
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
    let q = p as *const u8;
    println!("{}", q == &value as *const Thing as *const u8);
}
