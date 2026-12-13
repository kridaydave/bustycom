// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// A container whose only walk is its own `impl IntoIterator`: rustc's prelude puts
// the trait in scope, so `for x in bag` desugars to the container's `into_iter` and
// steps the iterator that call answers. This program carries no `use`, and its pair
// `for_user_into_iterator_used.rs` carries one: rustc's prelude makes them the same
// loop, and so does this build.
// ---
struct Countdown {
    n: u32,
}

impl Iterator for Countdown {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            None
        } else {
            self.n -= 1;
            Some(self.n + 1)
        }
    }
}

struct Bag {
    v: Vec<u32>,
}

impl IntoIterator for Bag {
    type Item = u32;
    type IntoIter = Countdown;
    fn into_iter(self) -> Countdown {
        Countdown { n: self.v.len() as u32 }
    }
}

fn main() {
    let b = Bag { v: vec![1, 2, 3] };
    let mut total = 0;
    for x in b {
        total += x;
    }
    println!("{}", total);
}
