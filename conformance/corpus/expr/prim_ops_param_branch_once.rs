// kind = "pass"
// stdout = "5\n5\n5\n5\n5\n"
// exit = 0
//
// Five programs that each move a `Copy`-less type parameter once **on every path**.
// A count of the name's occurrences would refuse all five, which is why the count is
// per path: each `if`/`match` arm starts from where the scrutinee left off, and reads
// inside an arm that has already diverged are not the join's business. The straight
// line versions beside this case — a `let` that binds the parameter and then reads it
// again, and `(a + b) + b` — must still refuse.
//
// The last two are the guard-hands-it-back idiom: the arm that returns, then the
// value again after the guard.
// ---
fn either<T>(c: bool, a: T) -> T {
    if c {
        a
    } else {
        a
    }
}

fn choose<T>(c: bool, a: T) -> T {
    match c {
        true => a,
        false => a,
    }
}

fn guard<T>(a: T, c: bool) -> T {
    if c {
        return a;
    }
    a
}

fn guard_match<T>(a: T, c: bool) -> T {
    match c {
        true => {
            return a;
        }
        false => {}
    }
    a
}

fn pick<T>(n: u8, a: T) -> T {
    match n {
        0 => a,
        1 => a,
        _ => a,
    }
}

fn main() {
    println!("{}", either(true, 5u8));
    println!("{}", choose(false, 5u8));
    println!("{}", guard(5u8, false));
    println!("{}", guard_match(5u8, false));
    println!("{}", pick(2, 5u8));
}
