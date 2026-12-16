// kind = "refuse"
// code = "BUSTY002"
// stdout = "1 3\n"
// exit = 0
//
// The direction the element arm must still refuse: an *owning* object as a
// container element, `Vec<Box<dyn Trait>>`. A borrowed object's slot holds two
// words and nothing is released per element, which is what lets `vec_of_dyn_
// references.rs` keep `Vec<&dyn Trait>`; giving an owning object up runs the
// dropper in its table, and a sequence's element walk here releases nothing. So
// the element row admits `owned: false` only, and this row is what says the arm
// did not widen to every object — a build that started accepting this program
// would copy a `Box<dyn Trait>` into two owners.
//
// The `stdout` and `exit` lines are what rustc does with this program.
// ---
extern crate alloc;

use alloc::boxed::Box;
use alloc::vec::Vec;

trait Greet {
    fn hi(&self) -> i64;
}

struct A {
    n: i64,
}

impl Greet for A {
    fn hi(&self) -> i64 {
        self.n
    }
}

fn main() {
    let mut objects: Vec<Box<dyn Greet>> = Vec::new();
    objects.push(Box::new(A { n: 3 }));
    let mut total = 0;
    for object in &objects {
        total += object.hi();
    }
    println!("{} {}", objects.len(), total);
}
