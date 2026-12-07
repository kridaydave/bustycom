// `while` with a counter, a nested loop, `break`, `continue`, and a condition
// that is an expression in its own right.
fn triangular(n: i64) -> i64 {
    let mut total = 0;
    let mut i = 1;
    while i <= n {
        total = total + i;
        i = i + 1;
    }
    total
}

fn count_odd_below(limit: i64) -> i64 {
    let mut i = 0;
    let mut found = 0;
    while i < limit {
        i = i + 1;
        if i % 2 == 0 {
            continue;
        }
        if i > 20 {
            break;
        }
        found = found + 1;
    }
    found
}

fn grid_lines() -> i64 {
    let mut rows = 0;
    let mut total = 0;
    while rows < 3 {
        let mut columns = 0;
        while columns < 4 {
            total = total + 1;
            columns = columns + 1;
        }
        rows = rows + 1;
    }
    total
}

fn main() {
    println!("{} {} {}", triangular(0), triangular(10), triangular(100));
    println!("{} {}", count_odd_below(10), count_odd_below(1000));
    println!("{}", grid_lines());
    let mut left = 3;
    while left > 0 && left != 1 {
        println!("{}", left);
        left = left - 1;
    }
}
