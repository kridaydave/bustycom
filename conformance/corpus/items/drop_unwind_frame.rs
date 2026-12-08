// kind = "pass"
// stdout = "before\ndrop 2\ndrop 1\n"
// exit = 101
//
// A panic releases the frame it happened in: the body's live locals are dropped
// newest first, in the order they are dropped when it returns, and only then does
// the process end with rustc's panic status. The message itself goes to stderr,
// which neither rig compares.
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
    let a = Noisy { id: 1 };
    println!("before");
    let b = Noisy { id: 2 };
    panic!("boom");
}
