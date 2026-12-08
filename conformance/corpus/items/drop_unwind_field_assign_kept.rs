// kind = "pass"
// stdout = "drop 1\nstored\ndrop 3\ndrop 2\n"
// exit = 101
//
// The value a field write stored is what the frame owns afterwards: an overwrite
// releases the old value, and a later panic releases the new one, then the other
// field, newest first.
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
    other: Noisy,
}

fn main() {
    let mut p = Pair { first: Noisy { id: 1 }, other: Noisy { id: 2 } };
    p.first = Noisy { id: 3 };
    println!("stored");
    panic!("after overwrite");
}
