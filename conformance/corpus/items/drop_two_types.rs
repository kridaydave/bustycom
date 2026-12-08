// kind = "pass"
// stdout = "x\nB 4\nA 3\nA 1\nB 2\n"
// exit = 0
//
// Two `Drop` impls in one crate, each with its own body: a struct that owns one of
// each runs both, and each type's glue is its own — a name lookup that stopped at
// "the first `drop` method" would run one type's body for the other.
// ---
struct A {
    id: i64,
}

impl Drop for A {
    fn drop(&mut self) {
        println!("A {}", self.id);
    }
}

struct B {
    id: i64,
}

impl Drop for B {
    fn drop(&mut self) {
        println!("B {}", self.id);
    }
}

struct Pair {
    a: A,
    b: B,
}

fn main() {
    let p = Pair { a: A { id: 1 }, b: B { id: 2 } };
    let a = A { id: 3 };
    let b = B { id: 4 };
    println!("x");
}
