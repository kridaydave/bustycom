// kind = "pass"
// stdout = "x\na 1\n"
// exit = 0
//
// Two `Drop` impls in one crate: each glue body declares its own callee, and a
// module that names one function twice is not a module.
// ---
struct A {
    id: i64,
}

impl Drop for A {
    fn drop(&mut self) {
        println!("a {}", self.id);
    }
}

struct B {
    id: i64,
}

impl Drop for B {
    fn drop(&mut self) {
        println!("b {}", self.id);
    }
}

fn main() {
    let a = A { id: 1 };
    println!("x");
}
