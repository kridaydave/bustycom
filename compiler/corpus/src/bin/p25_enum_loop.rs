// A move in one arm of a `match` inside a `loop`, and a `break` in another:
// the arm that leaves never reaches the back edge, so the value it moved is
// not moved at the top of the next iteration.

enum Step {
    Done,
    More(i64),
}

fn next_step(n: i64) -> Step {
    match n {
        0 => Step::Done,
        _ => Step::More(n - 1),
    }
}

fn count_down(start: i64) -> i64 {
    let mut step = next_step(start);
    let mut left = 0;
    loop {
        match step {
            Step::Done => break,
            Step::More(n) => {
                left = left + 1;
                step = next_step(n);
            }
        }
    }
    left
}

fn main() {
    println!("{}", count_down(4));
    println!("{}", count_down(0));
}
