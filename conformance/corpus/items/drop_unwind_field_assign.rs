// kind = "pass"
// stdout = "drop 1\ndrop 2\n"
// exit = 101
//
// A field write releases the field's old value, and a destructor that panics while
// it does must not be run a second time by the enclosing value's glue as the panic
// unwinds: the new value is stored before the old one's glue runs, so what the glue
// releases during the unwind is the value the assignment wrote.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
        if self.id == 1 {
            panic!("in drop");
        }
    }
}

struct Pair {
    first: Noisy,
    other: i64,
}

fn main() {
    let mut p = Pair { first: Noisy { id: 1 }, other: 7 };
    p.first = Noisy { id: 2 };
    println!("stored {}", p.other);
}
