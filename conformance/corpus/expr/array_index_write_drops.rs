// kind = "pass"
// stdout = "drop 1\ndone\ndrop 9\ndrop 2\n"
// exit = 0
//
// An index write releases the element it overwrites before it stores the new one,
// exactly as an assignment to a local releases what the local held.
// ---
struct M {
    n: i64,
}

impl Drop for M {
    fn drop(&mut self) {
        println!("drop {}", self.n);
    }
}

fn main() {
    let mut a = [M { n: 1 }, M { n: 2 }];
    a[0] = M { n: 9 };
    println!("done");
}
