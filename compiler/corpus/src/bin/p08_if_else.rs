// `if`/`else` as a statement and as a value, an `else if` chain, a nested
// block, and an `if` with no `else`.
fn classify(n: i32) -> i32 {
    if n < 0 {
        return -1;
    } else if n == 0 {
        0
    } else if n < 10 {
        1
    } else {
        2
    }
}

fn sign_word(n: i32) -> i32 {
    let code = if n >= 0 { 1 } else { 2 };
    code * 10
}

fn main() {
    println!("{} {} {} {}", classify(-5), classify(0), classify(3), classify(30));
    println!("{} {}", sign_word(0), sign_word(-1));
    let x: i32 = 7;
    if x > 5 {
        println!("big");
    }
    if x > 100 {
        println!("huge");
    } else {
        if x % 2 == 1 {
            println!("odd");
        }
    }
    let nested = if x > 3 { 10 } else { 20 };
    let both = nested + if x % 2 == 0 { 1 } else { 2 };
    println!("{}", both);
}
