// kind = "pass"
// stdout = "Some(Small { x: 1, y: true })\nSome(Small { x: 2, y: false })\nNone\nSome(Small { x: 7, y: false })\nSome(Small { x: 8, y: true })\n2\nSome(Named { name: \"aa\", n: 3 })\nNone\n[Named { name: \"aa\", n: 3 }]\n"
// exit = 0
//
// TLDR: a struct payload's `{:?}` is its own `Debug::fmt` — on the value a
// reference names, and on the value an owned payload holds.
//
// `Option<&T>` held a struct payload it could not print: `Vec<Small>::get`
// answered `Some(&Small)` and `{:?}` refused by name (a `BUSTY002`, "formatting
// a struct behind a reference this build does not do"). The owned shapes were
// worse — `{:?}` of an `Option<Small>` or a `Vec<Small>` reached MIR with no
// lowering and died as `BUSTY001`, an internal error reachable from an ordinary
// program. Both are the same missing dispatch: a struct's Debug is a `fmt` call
// that borrows the value, so a borrowed payload passes the address it already
// is and an owned payload borrows the local it was read into.
//
// `Named` owns a `String`, so a version that copied the payload to print it
// would either free the original's buffer or leak the copy: it prints here, in
// both the borrowed and the owned position, on the value where it lives.
//
// The `match` over `get(1)` is beside the `{:?}` of the same element: the value
// read for the Debug must be the value the program reads, not a copy that
// happens to agree.
// ---
#[derive(Debug)]
struct Small {
    x: i32,
    y: bool,
}

#[derive(Debug)]
struct Named {
    name: String,
    n: i32,
}

fn main() {
    let v = vec![Small { x: 1, y: true }, Small { x: 2, y: false }];
    println!("{:?}", v.get(0));
    println!("{:?}", v.get(1));
    println!("{:?}", v.get(9));
    let owned: Option<Small> = Some(Small { x: 7, y: false });
    println!("{:?}", owned);
    println!("{:?}", Some(Small { x: 8, y: true }));
    match v.get(1) {
        Some(s) => println!("{}", s.x),
        None => println!("none"),
    }
    let named = Named { name: String::from("aa"), n: 3 };
    let names = vec![named];
    println!("{:?}", names.get(0));
    println!("{:?}", names.get(1));
    println!("{:?}", names);
}
