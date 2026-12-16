// kind = "pass"
// stdout = "97 98\nx y\nsum 195\n"
// exit = 0
// ---
// A crate's own `bytes()` and `chars()`. proc-macro2's `Cursor` carries both as
// inherent methods answering `core::str::Bytes`/`Chars`, and its parsers write
// `for b in input.bytes()`. The `for` head used to match those two names as the
// `&str` surface and refuse every other receiver, so a crate that names a method
// the surface also names could not iterate it.
//
// The three loops are the receivers the shape has to decide between: a local, a
// method call's answer (whose temporary has to outlive the loop), and `chars`
// rather than `bytes` on the same type — plus a loop that writes through its
// binding, so the walk is not mistaken for a read-only view of the text.
struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    fn bytes(&self) -> core::str::Bytes<'a> {
        self.rest.bytes()
    }

    fn chars(&self) -> core::str::Chars<'a> {
        self.rest.chars()
    }
}

fn open() -> Cursor<'static> {
    Cursor { rest: "xy" }
}

fn main() {
    let c = Cursor { rest: "ab" };
    let mut first = true;
    for b in c.bytes() {
        if first {
            print!("{}", b);
            first = false;
        } else {
            println!(" {}", b);
        }
    }
    let mut first = true;
    for ch in open().chars() {
        if first {
            print!("{}", ch);
            first = false;
        } else {
            println!(" {}", ch);
        }
    }
    let mut sum = 0u32;
    for b in c.bytes() {
        sum += b as u32;
    }
    println!("sum {}", sum);
}
