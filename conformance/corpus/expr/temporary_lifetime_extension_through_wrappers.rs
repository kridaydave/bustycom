// kind = "pass"
// stdout = "2003\n99\n5\n6\n7\n8\nend\ndrop 8\ndrop 7\ndrop 6\ndrop 5\ndrop 99\ndrop 2\n"
// exit = 0
//
// A `let` initialiser's borrowed temporary lives as long as the binding, and
// rustc's rule is syntactic: it carries the borrow through an aggregate literal,
// a block tail, an `if` or `match` branch and the `dyn` coercion, and stops at a
// call argument or a method receiver. This build used to extend only the case
// where the borrow itself was the whole initialiser, so every wrapped shape
// released the slot at the end of the statement — and the first read here then
// read a slot the release had already zeroed, answering `2000` where rustc
// answers `2003`. No instrument could see it: a plausible number, no crash,
// valgrind clean.
// ---
trait Shape {
    fn id(&self) -> i64;
}

struct A {
    n: i64,
    s: String,
}

impl Shape for A {
    fn id(&self) -> i64 {
        self.n * 1000 + self.s.len() as i64
    }
}

impl Drop for A {
    fn drop(&mut self) {
        println!("drop {}", self.n);
    }
}

struct Holder<'a> {
    r: &'a A,
}

fn main() {
    let r: &dyn Shape = &A { n: 2, s: String::from("xyz") };
    let w = A { n: 99, s: String::from("ABC") };
    println!("{}", r.id());
    println!("{}", w.n);

    let c = true;
    let e: &A = if c { &A { n: 5, s: String::from("ab") } } else { &A { n: 1, s: String::new() } };
    let b: &A = { &A { n: 6, s: String::from("ab") } };
    let h = Holder { r: &A { n: 7, s: String::from("ab") } };
    let t: (&A,) = (&A { n: 8, s: String::from("ab") },);
    println!("{}", e.n);
    println!("{}", b.n);
    println!("{}", h.r.n);
    println!("{}", t.0.n);
    println!("end");
}
