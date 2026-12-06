// Functions that return nothing, called from a statement, from inside an `if`
// with no `else`, from a `while` body, and recursively. This is the most
// ordinary call shape there is, and a call to a `()`-returning function crosses
// objects exactly like any other.
fn banner(title: i64) {
    println!("== {} ==", title);
}

fn step(n: i64) {
    println!("step {}", n);
}

fn countdown(n: i64) {
    if n > 0 {
        step(n);
        countdown(n - 1);
    }
}

fn table(rows: i64) {
    let mut row = 1;
    while row <= rows {
        step(row);
        row = row + 1;
    }
}

fn classify(n: i64) -> bool {
    if n % 2 == 0 {
        println!("even {}", n);
        return true;
    }
    println!("odd {}", n);
    false
}

fn main() {
    banner(1);
    step(0);
    countdown(3);
    table(2);
    if classify(4) {
        banner(2);
    }
    let flag = classify(5);
    if flag {
        banner(3);
    } else {
        banner(4);
    }
}
