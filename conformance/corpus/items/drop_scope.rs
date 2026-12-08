// kind = "pass"
// stdout = "body\ndrop 2\ndrop 1\n"
// exit = 0
//
// `Drop` at the end of a scope: the locals are dropped newest first, after the
// statement that ends the scope.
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
    let a = Noisy { id: 1 };
    println!("body");
    let b = Noisy { id: 2 };
}
