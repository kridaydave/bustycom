// kind = "error"
// code = "E0382"
//
// The other side of the same check, and the shape that enters it: a by-value
// receiver really does move the binding, so calling a `self`-method with an
// argument twice is E0382 in rustc and must stay E0382 here. A zero-argument
// receiver never reaches the fix at all, which is why the guard takes an
// argument.
// ---
struct P {
    n: String,
}

impl P {
    fn add(self, x: i64) -> i64 {
        self.n.len() as i64 + x
    }
}

fn main() {
    let p = P { n: String::from("a") };
    let a = p.add(1);
    let b = p.add(2);
    println!("{} {}", a, b);
}
