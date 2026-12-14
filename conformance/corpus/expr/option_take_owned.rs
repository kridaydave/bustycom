// kind = "pass"
// stdout = "Some(5) true\nsecond\nNone\n"
// exit = 0
//
// The builder shape: `&mut self` hands its field out and leaves the field empty,
// which is what a `take()` on an owning payload is for. The `String`'s buffer
// moves to the answer with the words the option held — the slot is overwritten
// with `None` before anything can look through it — so the field is empty
// afterwards, a refill is taken again, and no buffer is freed twice or left
// behind.
// ---
struct B {
    name: Option<String>,
}

impl B {
    fn take_name(&mut self) -> Option<String> {
        self.name.take()
    }
    fn set_name(&mut self, n: &str) {
        self.name = Some(String::from(n));
    }
}

fn main() {
    let mut b = B { name: Some(String::from("first")) };
    let got = b.take_name();
    println!("{:?} {:?}", got.map(|s| s.len()), b.name.is_none());
    b.set_name("second");
    println!("{}", b.take_name().unwrap());
    println!("{:?}", b.take_name());
}
