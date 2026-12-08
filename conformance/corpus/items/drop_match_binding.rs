// kind = "pass"
// stdout = "full 1\ndrop 1\ndone\n"
// exit = 0
//
// A payload an arm binds is a local of the arm: it is dropped where the arm ends,
// before the code after the `match` runs.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

enum Slot {
    Full(Noisy),
    Empty,
}

fn main() {
    let s = Slot::Full(Noisy { id: 1 });
    match s {
        Slot::Full(n) => println!("full {}", n.id),
        Slot::Empty => println!("empty"),
    }
    println!("done");
}
