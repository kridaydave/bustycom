// kind = "refuse"
// code = "BUSTY002"
// stdout = "out 1\ndrop 1\n"
// exit = 0
//
// The same partial move with a `Drop` field: rustc moves the value out and drops
// it once, at the end of its new binding, and this build would drop it twice — so
// the read is refused by name.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

struct Holder {
    n: Noisy,
}

fn main() {
    let h = Holder { n: Noisy { id: 1 } };
    let out = h.n;
    println!("out {}", out.id);
}
