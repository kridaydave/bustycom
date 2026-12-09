//! `let` with no initializer: the binding exists at the `let` and holds nothing
//! until an assignment in a later statement fills it. A typed binding and one
//! whose type comes from its first assignment, `mut` and a reassignment after it,
//! a value assigned on every branch of an `if` and every arm of a `match`, a
//! `loop` that assigns on the way out, shadowing, and a destructor that runs only
//! on the paths that assigned.

struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn typed_then_assigned() -> i64 {
    let x: i64;
    x = 7;
    x
}

fn inferred(mark: bool) -> i64 {
    let x;
    if mark {
        x = 11;
    } else {
        x = 22;
    }
    x
}

fn chained() -> i64 {
    let a: i64;
    if true {
        a = 1;
    } else {
        a = 2;
    }
    let b;
    b = a * 10;
    b
}

fn loop_assign() -> i64 {
    let x;
    loop {
        x = 9;
        break;
    }
    x
}

fn match_assign(n: i64) -> i64 {
    let x;
    match n {
        0 => x = 100,
        1 => x = 101,
        _ => x = 102,
    }
    x
}

fn shadowed() -> i64 {
    let x = 1;
    let first = x;
    let x;
    x = first + 41;
    let x = x + 1;
    x
}

fn maybe_drop(take: bool) {
    let first: Noisy;
    if take {
        first = Noisy { id: 1 };
        println!("first {}", first.id);
    }
    let second: Noisy;
    second = Noisy { id: 2 };
    println!("second {}", second.id);
}

fn main() {
    let mut total: i64;
    total = 0;
    println!("{}", typed_then_assigned());
    println!("{}", inferred(true));
    println!("{}", inferred(false));
    println!("{}", chained());
    println!("{}", loop_assign());
    println!("{}", match_assign(0));
    println!("{}", match_assign(1));
    println!("{}", match_assign(5));
    println!("{}", shadowed());
    total = total + 1;
    println!("{}", total);
    maybe_drop(true);
    maybe_drop(false);
}
