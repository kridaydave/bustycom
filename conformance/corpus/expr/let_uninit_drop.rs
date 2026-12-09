// kind = "pass"
// stdout = "b 2\ndrop 2\n"
// exit = 0
//
// The drop flag a `let x;` needs: the binding `a` is assigned on a path that
// never runs, so its destructor must not run at the end of the scope, while `b`'s
// does.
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
    let a: N;
    if false {
        a = N { id: 1 };
    }
    let b: N;
    b = N { id: 2 };
    println!("b {}", b.id);
}
