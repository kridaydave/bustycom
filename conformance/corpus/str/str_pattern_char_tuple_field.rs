// kind = "pass"
// stdout = "true true false\n"
// exit = 0
//
// A tuple struct's field — `self.1.contains(ch)` — which names its place by index
// rather than by name. The pattern's encoding does not depend on how the receiver's
// field is spelled, which is what this pins.
// ---
struct Frame<'a>(u32, &'a str);

impl<'a> Frame<'a> {
    fn carries(&self, ch: char) -> bool {
        self.1.contains(ch)
    }
}

fn main() {
    let frame = Frame(7, "héllo");
    let e = 'é';
    println!("{} {} {}", frame.carries(e), frame.carries('l'), frame.carries('z'));
}
