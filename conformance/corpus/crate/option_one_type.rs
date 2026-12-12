// kind = "pass"
// stdout = "1\n7\n3\n-1\nsome 7\nSome(5) None\n"
// exit = 0
//
// TLDR: `use std::option::Option` binds the one `Option` there is, so an
// annotation under that name and a value from `Some(..)` are one type.
//
// This build carries the option as the tag-and-payload type `Some`/`None`
// build, under a declared item whose *name* a type position reads. Importing the
// name therefore used to bind a second, distinct enum: the annotation was an
// ADT and the value was the builtin, and the two did not unify (`E0308 expected
// Option, found Option<_>` on master). Every seam a program can write is here:
// an annotation against a `Some(..)` value, a function that takes one spelling
// and returns the other, a `match` over `Some`/`None` written with the imported
// name, and `?` carrying an `Option` out of a body that declares one.
// ---
use std::option::Option;

fn make() -> Option<i32> {
    Some(7)
}

fn take(v: Option<i32>) -> i32 {
    match v {
        Option::Some(x) => x,
        Option::None => -1,
    }
}

fn halved(v: Vec<i32>) -> Option<i32> {
    let first = v.get(0)?;
    Some(*first / 2)
}

fn main() {
    let x: Option<i32> = Some(1);
    println!("{}", x.unwrap_or(0));
    let y: Option<i32> = make();
    println!("{}", y.unwrap_or(-2));
    println!("{}", take(Some(3)));
    println!("{}", take(None));
    match make() {
        Some(n) => println!("some {n}"),
        None => println!("none"),
    }
    println!("{:?} {:?}", halved(vec![10]), halved(Vec::new()));
}
