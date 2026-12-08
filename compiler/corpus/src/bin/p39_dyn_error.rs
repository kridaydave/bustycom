//! `Box<dyn Error>` as a return type: an error that is an object rather than a
//! concrete type, built by a function that returns one and read by a caller that
//! cannot name it.
//!
//! `Error` is the floor's own trait and it has two supertraits, `Debug` and
//! `Display`, so a `dyn Error` table holds three traits' methods: `description`
//! from `Error`, and a `fmt` from each of the two. The two are the same method
//! name in one table, and which slot `{}` reaches is decided by which trait
//! declares it — that is the part of a flattened table a name alone cannot
//! resolve. `Holder` carries an object in a field, so the table's slot 0 is what
//! releases it: nothing in this file names the concrete type at that point.

use core::fmt::{self, Debug, Display};
use std::error::Error;
use std::result::Result;

struct Neg {
    code: i64,
}

struct Zero {
    n: i64,
}

impl Display for Neg {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "neg {}", self.code);
        fmt::Result::Ok(())
    }
}

impl Debug for Neg {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Neg({})", self.code);
        fmt::Result::Ok(())
    }
}

impl Error for Neg {
    fn description(&self) -> &str {
        "a negative count"
    }
}

impl Display for Zero {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("zero");
        fmt::Result::Ok(())
    }
}

impl Debug for Zero {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Zero");
        fmt::Result::Ok(())
    }
}

impl Error for Zero {
    fn description(&self) -> &str {
        "nothing at all"
    }
}

struct Holder {
    why: Box<dyn Error>,
    tag: i64,
}

fn check(v: i64) -> Result<i64, Box<dyn Error>> {
    if v < 0 {
        return Result::Err(Box::new(Neg { code: v }));
    }
    if v == 0 {
        return Result::Err(Box::new(Zero { n: 0 }));
    }
    Result::Ok(v * 2)
}

fn describe(e: &dyn Error) -> i64 {
    println!("{} / {}", e.description(), e);
    e.description().len() as i64
}

fn main() {
    let neg = Neg { code: 4 };
    let as_object: &dyn Error = &neg;
    println!("{}", describe(as_object));

    // The return type is an object, so the caller reads it through the table the
    // callee built — and the payload of the `Result` is the same two words.
    match check(-2) {
        Result::Ok(n) => println!("ok {}", n),
        Result::Err(e) => println!("err {}", e),
    }
    match check(0) {
        Result::Ok(n) => println!("ok {}", n),
        Result::Err(e) => println!("err {}", e),
    }
    match check(21) {
        Result::Ok(n) => println!("ok {}", n),
        Result::Err(e) => println!("err {}", e),
    }

    // An object in a field: the struct's glue runs the field's drop glue, which is
    // the table's slot 0 for whatever concrete type was put there.
    let holder = Holder { why: Box::new(Neg { code: 9 }), tag: 7 };
    println!("{}", holder.tag * 10);
    println!("{}", holder.why.description());
}
