// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `countdown.into_iter()` on a type that implements `Iterator` and nothing else:
// rustc's blanket `impl<I: Iterator> IntoIterator for I` answers it with the value
// itself and `IntoIter = I`. The obligation half of that impl was already answered
// by name, so a bound like `I: IntoIterator` accepted the value while the *call*
// was an `E0599` — and the floor's `DebugList::entries` is exactly this call, which
// is where `proc-macro2`'s `token_stream::IntoIter` debug impl stopped the crate.
// ---
struct Countdown {
    left: u8,
}

impl Iterator for Countdown {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        Some(self.left)
    }
}

fn main() {
    let countdown = Countdown { left: 3 };
    let mut it = countdown.into_iter();
    let mut total = 0u16;
    loop {
        match it.next() {
            Some(value) => {
                total += value as u16;
            }
            None => break,
        }
    }
    println!("{}", total);
}
