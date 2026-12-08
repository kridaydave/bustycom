// kind = "pass"
// stdout = "alive 7\ndrop 7\n"
// exit = 0
//
// A boxed value that implements `Drop`: the glue runs the value's own `drop` and
// then frees the allocation it lived in.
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
    let b = Box::new(Noisy { id: 7 });
    println!("alive {}", b.id);
}
