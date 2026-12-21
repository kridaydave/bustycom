//! `map_err` on `fmt::Result`: rustc's `fmt::Result` *is* `Result<(), Error>`,
//! so a `write!(..)` that the caller must turn into its own error type is an
//! ordinary `map_err`. This build declares the type nominally, and the method
//! answers the generic `Result` the caller's binding names.

use std::fmt;

type Fmt = fmt::Result;

fn check(ok: bool, calls: &mut i32) -> Result<(), String> {
    let result: Fmt = if ok { Ok(()) } else { Err(fmt::Error) };
    result.map_err(|_| {
        *calls = *calls + 1;
        let mut text = String::from("format failed");
        text.push('!');
        text
    })
}

fn narrowed(ok: bool) -> Result<(), String> {
    let mut sink = String::new();
    let result: fmt::Result = if ok { Ok(()) } else { Err(fmt::Error) };
    result.map_err(|_| String::from("narrowed"))?;
    sink.push('x');
    println!("sink {}", sink);
    Ok(())
}

fn main() {
    let mut calls = 0;
    match check(true, &mut calls) {
        Ok(()) => println!("ok calls {}", calls),
        Err(error) => println!("err {} calls {}", error, calls),
    }
    match check(false, &mut calls) {
        Ok(()) => println!("ok calls {}", calls),
        Err(error) => println!("err {} calls {}", error, calls),
    }
    println!("calls {}", calls);
    match narrowed(true) {
        Ok(()) => println!("narrow ok"),
        Err(error) => println!("narrow err {}", error),
    }
    match narrowed(false) {
        Ok(()) => println!("narrow ok"),
        Err(error) => println!("narrow err {}", error),
    }
}
