// kind = "pass"
// stdout = "drop 10\n1\ndrop 20\ndrop 10\n0\n"
// exit = 0
//
// `Drop` on the way out: an early `return` drops what the body still owns, and so
// does falling off the end. The returned value is moved out, never dropped.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn take(n: i64) -> i64 {
    let d = Noisy { id: 10 };
    if n > 0 {
        return n;
    }
    let e = Noisy { id: 20 };
    n
}

fn main() {
    println!("{}", take(1));
    println!("{}", take(0));
}
