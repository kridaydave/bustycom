// kind = "pass"
// stdout = "5\ndrop 4\n9\ndrop 9\n"
// exit = 0
//
// A field read through a `Box` that is not a local: the pointee's other fields are
// released by the box's glue at the end of the statement, so the value prints first
// and the destructor runs after it — for a box built in place and for one returned
// from a call.
// ---
struct N {
    id: i64,
}

impl Drop for N {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

struct P {
    x: i64,
    m: N,
}

fn mkb(n: i64) -> Box<P> {
    Box::new(P { x: n, m: N { id: n } })
}

fn main() {
    println!("{}", Box::new(P { x: 5, m: N { id: 4 } }).x);
    println!("{}", mkb(9).x);
}
