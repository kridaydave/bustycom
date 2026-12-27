// kind = "pass"
// stdout = "true\nfalse\n"
// exit = 0
// ---
struct Results {
    next: i32,
    stop: i32,
}

impl Iterator for Results {
    type Item = Result<i32, i32>;

    fn next(&mut self) -> Option<Result<i32, i32>> {
        if self.next == self.stop {
            return None;
        }
        let value = self.next;
        self.next = self.next + 1;
        Some(Ok(value))
    }
}

fn main() {
    let mut a = Results { next: 0, stop: 2 };
    println!("{}", a.any(|item| item.map(|value| value > 0).unwrap_or(false)));
    let mut b = Results { next: 0, stop: 0 };
    println!("{}", b.any(|item| item.map(|value| value > 0).unwrap_or(false)));
}
