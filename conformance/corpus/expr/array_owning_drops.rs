// kind = "pass"
// stdout = "done\ndrop 1\ndrop 2\n"
// exit = 0
//
// An array of values that own something: every element is released at the end of
// the scope that holds the array, in order, and none of them when the array is
// built. Reading a whole element that owns something is refused by name
// (`a[0]`, a partial move of the array), which is why nothing here reads one.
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
    let a = [M { n: 1 }, M { n: 2 }];
    println!("done");
}
