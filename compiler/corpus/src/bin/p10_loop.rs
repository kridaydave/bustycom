// `loop` with `break` and `continue`, a loop whose body diverges on some paths,
// and a nested pair where only the inner one breaks.
fn first_square_over(limit: i64) -> i64 {
    let mut i = 1;
    loop {
        let square = i * i;
        if square > limit {
            break;
        }
        i = i + 1;
    }
    i
}

fn sum_even(limit: i64) -> i64 {
    let mut i = 0;
    let mut total = 0;
    loop {
        if i >= limit {
            break;
        }
        i = i + 1;
        if i % 2 == 1 {
            continue;
        }
        total = total + i;
    }
    total
}

fn main() {
    println!("{} {} {}", first_square_over(0), first_square_over(50), first_square_over(1000));
    println!("{}", sum_even(100));
    let mut outer = 0;
    let mut seen = 0;
    while outer < 2 {
        let mut inner = 0;
        loop {
            if inner == 3 {
                break;
            }
            seen = seen + 1;
            inner = inner + 1;
        }
        outer = outer + 1;
    }
    println!("{}", seen);
}
