// kind = "pass"
// stdout = "in 3\ndrop 3\nafter\n"
// exit = 0
//
// A parameter owns its value: a box passed by value is dropped where the callee
// ends, not where the caller resumes.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn consume(b: Box<Noisy>) {
    println!("in {}", b.id);
}

fn main() {
    let b = Box::new(Noisy { id: 3 });
    consume(b);
    println!("after");
}
