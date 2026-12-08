// kind = "pass"
// stdout = "q 1\ndrop 1\ndrop 2\n"
// exit = 0
//
// The same rule with no box in the program: a local moved into another binding
// holds nothing, so assigning it again runs no destructor for the value that left,
// and the value that arrives runs its own at the end.
// ---
struct N {
    id: i64,
}

impl Drop for N {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn main() {
    let mut p = N { id: 1 };
    let q = p;
    p = N { id: 2 };
    println!("q {}", q.id);
}
