//! The adapters a build script chains to build a command line:
//! `Option::filter`, `Option::into_iter`, `Vec::chain` (with a vector, an
//! `Option` and `iter::once`), and `next` on the result — which leaves the rest
//! of the elements behind it, in order, for the `for` loop that follows.

fn kept_or_not(value: Option<i64>, positive: bool) -> Option<i64> {
    if positive {
        value.filter(|n| *n > 0)
    } else {
        value.filter(|n| *n < 0)
    }
}

fn main() {
    let kept = kept_or_not(Some(41), true);
    println!("kept {}", kept.is_some());

    let dropped = kept_or_not(Some(-3), true);
    println!("dropped {}", dropped.is_some());

    let empty: Option<i64> = None;
    let mut seen = 0;
    for _ in empty.into_iter() {
        seen = seen + 1;
    }
    println!("none into_iter {}", seen);

    let mut tail: Vec<i64> = Vec::new();
    tail.push(7);
    let chained = kept.into_iter().chain(tail).chain(std::iter::once(9i64));
    let mut parts = chained;
    match parts.next() {
        Some(head) => println!("head {}", head),
        None => println!("head none"),
    }
    let mut rest = 0;
    for part in parts {
        println!("then {}", part);
        rest = rest + 1;
    }
    println!("rest {}", rest);

    let absent: Option<i64> = None;
    let mut nothing = absent.into_iter().chain(std::iter::once(1i64));
    match nothing.next() {
        Some(head) => println!("absent head {}", head),
        None => println!("absent head none"),
    }
    let mut left = 0;
    for _ in nothing {
        left = left + 1;
    }
    println!("absent rest {}", left);
}
