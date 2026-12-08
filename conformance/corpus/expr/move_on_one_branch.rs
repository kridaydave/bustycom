// kind = "pass"
// stdout = "drop 1\np 2\ndrop 2\n"
// exit = 0
//
// A value moved on one branch of an `if` and kept on the other: the drop flag is a
// runtime value, so the destructor runs where the value was kept and not where it
// left. rustc's output for the same program.
// ---
struct N {
    id: i64,
}

impl Drop for N {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn main() {
    let c = false;
    let mut p = N { id: 1 };
    if c {
        let q = p;
        println!("q {}", q.id);
    }
    p = N { id: 2 };
    println!("p {}", p.id);
}
