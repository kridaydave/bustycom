// kind = "pass"
// stdout = "x hi 7\n1\nend\ndrop t\n"
// exit = 0
//
// rustc's temporary-lifetime rule, which is a rule about the *initialiser* of a
// `let` and nothing else: a temporary reached through nothing but borrows and field
// projections lives as long as the binding. `a`, `b` and `c` read their slots after
// the call that built each one has returned, and the slot an owning value sits in
// is released where the block ends — after `end`, which is where rustc prints the
// drop line too.
//
// Before the rule landed each of these was "a borrow of a temporary (the
// temporary-lifetime rule)", and an annotated spelling of the same program
// (`let a: &String = &String::from("x");`) compiled to a reference into a slot the
// statement had already released, printing an empty string.
// ---
struct Pair {
    text: String,
    n: i64,
}

fn make() -> Pair {
    Pair { text: String::from("hi"), n: 7 }
}

struct Noisy(String);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn noisy() -> Noisy {
    Noisy(String::from("t"))
}

fn main() {
    let a = &String::from("x");
    let b = &make().text;
    let c = &make().n;
    let d = &noisy();
    println!("{} {} {}", a, b, c);
    println!("{}", d.0.len());
    println!("end");
}
