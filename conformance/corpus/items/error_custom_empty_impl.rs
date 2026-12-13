// kind = "pass"
// stdout = "7 eight x\ndone\n"
// exit = 0
//
// An empty `impl std::error::Error for MyErr {}` beside a serde-shaped error trait:
// `custom` is generic over the message, the trait requires `std::error::Error` as a
// supertrait, and the call goes through a type parameter rather than a concrete
// name. rustc compiles this because `std::error::Error` has no required member left -
// `description`, `source` and `cause` are all provided. This build declared
// `description` as the trait's one method and demanded every declared method in an
// impl, so the empty block was `E0046` here and the `custom` beside it was never
// reached. The three messages are a number, a string and a char so the generic
// parameter is instantiated three times.
// ---
use std::fmt::{Debug, Display};

trait SerError: Sized + std::error::Error {
    fn custom<T>(msg: T) -> Self
    where
        T: Display;
}

#[derive(Debug)]
struct MyErr {
    msg: String,
}

impl Display for MyErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.msg)
    }
}

impl std::error::Error for MyErr {}

impl SerError for MyErr {
    fn custom<T>(msg: T) -> Self
    where
        T: Display,
    {
        MyErr { msg: format!("{}", msg) }
    }
}

fn report<T: Display, E: SerError>(msg: T) -> E {
    E::custom(msg)
}

fn main() {
    let a: MyErr = report(7);
    let b: MyErr = report("eight");
    let c: MyErr = report('x');
    println!("{} {} {}", a.msg, b.msg, c.msg);
    println!("done");
}
