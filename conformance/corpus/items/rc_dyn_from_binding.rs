// kind = "pass"
// stdout = "5\nrelease 5\n"
// exit = 0
//
// `Rc`'s half of the same coercion: an `Rc<Echo>` where an `Rc<dyn Speak>` was
// declared. The two share one block shape and one release path, so this row fails
// if the counted release learns only about `Arc` — the value's destructor is what
// says so, and the block is what valgrind watches.
// ---
use std::rc::Rc;

trait Speak {
    fn say(&self) -> i64;
}

struct Echo {
    value: i64,
}

impl Speak for Echo {
    fn say(&self) -> i64 {
        self.value
    }
}

impl Drop for Echo {
    fn drop(&mut self) {
        println!("release {}", self.value);
    }
}

fn main() {
    let first = Rc::new(Echo { value: 5 });
    let object: Rc<dyn Speak> = first;
    println!("{}", object.say());
}
