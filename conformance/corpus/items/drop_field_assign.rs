// kind = "pass"
// stdout = "drop 1\nafter\ndrop 2\n"
// exit = 0
//
// An assignment to a field drops the value the field already held, before the new
// one is written, exactly as an assignment to a whole local does.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

struct Pair {
    first: Noisy,
}

fn main() {
    let mut p = Pair { first: Noisy { id: 1 } };
    p.first = Noisy { id: 2 };
    println!("after");
}
