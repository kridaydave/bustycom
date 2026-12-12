// kind = "error"
// code = "E0382"
//
// The other side of the same check: a by-value receiver really does move the
// binding, so calling it twice is E0382 in rustc and must stay E0382 here. The
// one-argument borrow fix must not silence this.
// ---
struct P {
    n: String,
}

impl P {
    fn take(self) -> i64 {
        self.n.len() as i64
    }
}

fn main() {
    let p = P { n: String::from("a") };
    let a = p.take();
    let b = p.take();
    println!("{} {}", a, b);
}
