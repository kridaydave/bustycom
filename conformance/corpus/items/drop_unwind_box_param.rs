// kind = "pass"
// stdout = "drop 5\n"
// exit = 101
//
// A body that diverges releases nothing itself — its own drops sit after the panic
// and never run — so the only `free` in that module is the one the unwind's cleanup
// makes for the box parameter. The frame still owns it, and rustc releases it.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn take(b: Box<Noisy>) {
    panic!("gone");
}

fn main() {
    let b = Box::new(Noisy { id: 5 });
    take(b);
}
