// kind = "pass"
// stdout = "moved 5\ndrop 5\n"
// exit = 0
//
// Moving a value out of a box: the new binding owns the value, so its glue runs
// once — at the end of the binding that took it — and the allocation is released
// without running the pointee's drop a second time.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn main() {
    let b = Box::new(Noisy { id: 5 });
    let n = *b;
    println!("moved {}", n.id);
}
