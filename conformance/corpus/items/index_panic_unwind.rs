// kind = "pass"
// stdout = "1\ndrop 2\ndrop 1\n"
// exit = 101
//
// The bounds check is a panic like any other: an index past the end unwinds the
// frame that indexed, so what the frame still owned is released before the process
// ends with rustc's status.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn pick() -> usize {
    3
}

fn main() {
    let b = Box::new(Noisy { id: 1 });
    let rows = [1, 2];
    let n = Noisy { id: 2 };
    println!("{}", b.id);
    println!("{}", rows[pick()]);
}
