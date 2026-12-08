// kind = "pass"
// stdout = "q 1\ndrop 1\ndrop 2\n"
// exit = 0
//
// The store happens on one path only: the binding was moved out before the `if`,
// assigned again inside it, and holds the new value at the end. A drop flag makes
// both paths right — the old value is released once, by the binding that took it.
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
    let c = true;
    let mut p = N { id: 1 };
    let q = p;
    if c {
        p = N { id: 2 };
    }
    println!("q {}", q.id);
}
