// kind = "pass"
// stdout = "7\n"
// exit = 0
// ---
//
// `<T as Iterator>::Item` read through a generic parameter: the function takes any
// iterator by bound and answers `Option<T::Item>`, which the caller's own type
// settles. It is the shape a slice-and-iterator program reaches for next.
fn first<T: Iterator>(walk: T) -> Option<T::Item> {
    let mut walk = walk;
    walk.next()
}

struct Countdown {
    left: u8,
}

impl Iterator for Countdown {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        if self.left == 0 {
            None
        } else {
            self.left = self.left - 1;
            Some(7)
        }
    }
}

fn main() {
    let found: Option<u8> = first(Countdown { left: 2 });
    match found {
        Some(value) => println!("{}", value),
        None => println!("none"),
    }
}
