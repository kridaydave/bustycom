// kind = "pass"
// stdout = "8 6\n99\ndrop 99\ndrop 6\ndrop 8\n"
// exit = 0
//
// rustc's temporary-lifetime extension is a rule about a `let` statement, not
// about the shape of its pattern. A tuple pattern and a `let`-`else` pattern both
// keep the temporarily borrowed `A` alive until the end of the block, so the
// values drop in reverse declaration order after the last print. This build
// extended only the bare-binding `let`, so both slots were released where the
// statement ended: the drop lines came first and the reads that followed read
// slots nothing held any more.
// ---
struct A {
    n: i64,
    s: String,
}

impl Drop for A {
    fn drop(&mut self) {
        println!("drop {}", self.n);
    }
}

fn main() {
    let (r,) = (&A { n: 8, s: String::from("ab") },);
    let Some(q) = Some(&A { n: 6, s: String::from("cd") }) else { return; };
    let w = A { n: 99, s: String::from("ABC") };
    println!("{} {}", r.n, q.n);
    println!("{}", w.n);
}
