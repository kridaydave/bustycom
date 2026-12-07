// A `match` over an integer binding whose type is not written down, and the same
// enum value matched twice: binding a scalar payload copies it, so the value is
// still usable after the first match.

enum Step {
    Done,
    More(i64),
}

fn next(n: i64) -> i64 {
    n + 1
}

fn main() {
    let n = 3;
    match n {
        0 => println!("zero"),
        _ => println!("{}", next(n)),
    }
    match n {
        0 => println!("zero again"),
        _ => println!("still {}", n),
    }
    let step = Step::More(7);
    match step {
        Step::More(v) => println!("{}", v),
        Step::Done => println!("done"),
    }
    match step {
        Step::More(v) => println!("again {}", v),
        Step::Done => println!("done"),
    }
    let mut counter = 0;
    let mut state = Step::More(0);
    loop {
        match state {
            Step::Done => break,
            _ => {
                counter = counter + 1;
                match counter {
                    3 => state = Step::Done,
                    _ => {}
                }
            }
        }
    }
    println!("{}", counter);
}
