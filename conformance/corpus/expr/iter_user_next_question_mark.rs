// kind = "pass"
// stdout = "Some(20)\nSome(10)\nNone\n"
// exit = 0
//
// `?` on what a user iterator's `next` answered: the payload flows out of the
// helper as an `Option`, and the third call has no payload left to propagate, so the
// caller sees `None`. The arithmetic (`v * 10`) is what proves the payload is the
// item and not a tag.
// ---
struct Countdown {
    n: u32,
}

impl Iterator for Countdown {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        self.n = self.n - 1;
        Some(self.n + 1)
    }
}

fn take(c: &mut Countdown) -> Option<u32> {
    let v = c.next()?;
    Some(v * 10)
}

fn main() {
    let mut c = Countdown { n: 2 };
    println!("{:?}", take(&mut c));
    println!("{:?}", take(&mut c));
    println!("{:?}", take(&mut c));
}
