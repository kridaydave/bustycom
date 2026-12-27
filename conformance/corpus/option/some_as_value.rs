// kind = "pass"
// stdout = "5\nx\n"
// exit = 0
//
// `Some` used as a value is the `Option` constructor function: `.map(Some)` over
// a `Result<u32, _>` wraps the payload. The second half is the shape syn writes
// in `impl Parse for Option<Label>`: the receiver's payload is still an open
// generic when the closure body moves it into `Some`, so the constructor must not
// read the expression twice.
// ---
struct Label {
    name: String,
}

trait Zero {
    fn zero() -> Self;
}

impl Zero for Label {
    fn zero() -> Self {
        Label { name: String::from("x") }
    }
}

fn parse<T: Zero>() -> Result<T, ()> {
    Ok(T::zero())
}

fn main() {
    let r: Result<u32, ()> = Ok(5);
    let f = r.map(Some);
    match f {
        Ok(Some(x)) => println!("{}", x),
        _ => println!("no"),
    }
    let g: Result<Option<Label>, ()> = parse().map(Some);
    match g {
        Ok(Some(l)) => println!("{}", l.name),
        _ => println!("no"),
    }
}
