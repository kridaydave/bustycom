struct Pair {
    left: i64,
    right: i64,
}

impl Pair {
    fn gcd(&self) -> i64 {
        gcd(self.left, self.right)
    }

    fn swapped(&self) -> Pair {
        Pair { left: self.right, right: self.left }
    }

    fn scale(&mut self, by: i64) {
        self.left = self.left * by;
        self.right = self.right * by;
    }
}

struct Meter(i64);

enum Step {
    Done,
    More(i64),
}

fn gcd(a: i64, b: i64) -> i64 {
    let mut x = a;
    let mut y = b;
    while y != 0 {
        let next = x % y;
        x = y;
        y = next;
    }
    x
}

fn collatz_steps(start: i64) -> i64 {
    let mut n = start;
    let mut steps = 0;
    loop {
        if n == 1 {
            break;
        }
        if n % 2 == 0 {
            n = n / 2;
        } else {
            n = 3 * n + 1;
        }
        steps = steps + 1;
    }
    steps
}

fn fib(n: i64) -> i64 {
    if n < 2 {
        return n;
    }
    fib(n - 1) + fib(n - 2)
}

fn next_step(n: i64) -> Step {
    match n {
        0 => Step::Done,
        _ => Step::More(n - 1),
    }
}

fn main() {
    println!("gcd(48, 18) = {}", gcd(48, 18));

    let mut pair = Pair { left: 48, right: 18 };
    println!("pair.gcd() = {}", pair.gcd());
    let flipped = pair.swapped();
    println!("flipped = {} {}", flipped.left, flipped.right);
    pair.scale(2);
    println!("scaled = {} {}", pair.left, pair.right);

    let meter = Meter(7);
    println!("meter = {}", meter.0);

    let mut step = next_step(3);
    let mut taken = 0;
    loop {
        match step {
            Step::Done => break,
            Step::More(n) => {
                taken = taken + 1;
                step = next_step(n);
            }
        }
    }
    println!("steps walked = {}", taken);

    println!("collatz(27) = {}", collatz_steps(27));
    println!("fib(15) = {}", fib(15));
    let ratio: f64 = 1.0 / 4.0;
    if ratio * 4.0 == 1.0 {
        println!("float identity holds");
    }
}
