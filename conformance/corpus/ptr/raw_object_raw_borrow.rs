// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `&raw const *p` where `p: *const dyn Trait`: the raw borrow of a dereference
// that names an unsized place. The place's two words are the pointer's, so the
// borrow is the pair and the second read through it finds the same value and the
// same table.
//
// `&raw` was refused by both front ends ("a raw borrow (`&raw …`) is not
// implemented in this build") and is a program rustc runs, so the spelling is
// parsed now in the fast parser and in the `syn` one, into the tree `addr_of!`
// already built.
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
    let r = unsafe { &raw const *p };
    println!("{}", unsafe { (*r).get() });
}
