// kind = "pass"
// stdout = "drop 1\n"
// exit = 101
//
// A binding whose `let` the panic never reached holds nothing: the drop flag that
// guards every release starts out false, so the unwind releases the locals that
// exist at the panic and no others.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn lands() -> i64 {
    0
}

fn main() {
    let a = Noisy { id: 1 };
    let c = lands();
    if c == 0 {
        panic!("early");
    }
    let b = Noisy { id: 2 };
    println!("{}", b.id);
}
