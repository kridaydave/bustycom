//! `bool::then_some`: the value in an `Option` where the flag is set, `None`
//! where it is not — and the argument is built either way, which is the whole
//! difference from `then`'s closure.

fn flag(value: bool) -> Option<i32> {
    value.then_some(5)
}

fn text(value: bool) -> Option<&'static str> {
    value.then_some("yes")
}

fn numbered(value: bool, seed: i32) -> Option<i32> {
    value.then_some(seed * 2)
}

fn counted(value: bool, calls: &mut i32) -> Option<u8> {
    value.then_some({
        *calls = *calls + 1;
        7
    })
}

fn main() {
    match flag(true) {
        Some(value) => println!("flag some {}", value),
        None => println!("flag none"),
    }
    match flag(false) {
        Some(value) => println!("flag some {}", value),
        None => println!("flag none"),
    }
    match text(false) {
        Some(value) => println!("text some {}", value),
        None => println!("text none"),
    }
    match text(true) {
        Some(value) => println!("text some {}", value),
        None => println!("text none"),
    }
    match numbered(true, 4) {
        Some(value) => println!("numbered some {}", value),
        None => println!("numbered none"),
    }
    // The argument is built on both arms, as rustc's is: the counter moves
    // whether the flag is set or not.
    let mut calls = 0;
    match counted(true, &mut calls) {
        Some(value) => println!("counted some {} calls {}", value, calls),
        None => println!("counted none"),
    }
    match counted(false, &mut calls) {
        Some(value) => println!("counted some {} calls {}", value, calls),
        None => println!("counted none"),
    }
    println!("calls {}", calls);
    let inline: Option<u8> = true.then_some(3);
    match inline {
        Some(value) => println!("inline {}", value),
        None => println!("inline none"),
    }
}
