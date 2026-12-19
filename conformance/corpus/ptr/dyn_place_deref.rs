// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `(*q).get()` where `q: &dyn Trait` — no `unsafe`, no raw pointer: a
// dereference of an object written out in front of the method call.
//
// It printed nothing and died: the receiver's unsized place was borrowed as if
// its first word were the pair, so the table the call dispatched through was the
// value's own first word. The pair a dereference of an object names is the
// pointer's, and that is what the dispatch is handed now.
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
    let q: &dyn Trait = &value;
    println!("{}", (*q).get());
}
