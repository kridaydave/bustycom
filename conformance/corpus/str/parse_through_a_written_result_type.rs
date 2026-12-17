// kind = "pass"
// stdout = "3fb999999999999a\n40200000\n127.0.0.1\n"
// exit = 0
//
// The width written on the place the answer goes, one level in: `let parsed:
// Result<f64, ParseFloatError> = text.parse();`. The expectation at the call is a
// `Result`, whose payload is the width, and rustc settles `parse`'s type argument
// from exactly there.
//
// Naming the error is part of the shape: rustc has `ParseFloatError` in
// `core::num` and re-exports it at `std::num`, and this build declares it in
// `std::str` and binds both of those spellings to it, so the import a program
// actually writes resolves.
//
// The `Ipv4Addr` line is the same lookthrough over a type whose `parse` reaches
// its own `FromStr` impl rather than a width: before that lookthrough it refused
// with `expected \`Result\`, found \`Result<{integer}, ParseIntError>\``, because the
// payload defaulted to an integer the annotation never mentioned.
//
// Expected text was taken from rustc 1.99.0 running the same program.
// ---
use std::net::{AddrParseError, Ipv4Addr};
use std::num::ParseFloatError;

fn main() {
    let text = "0.1000000000000000055511151231257827";
    let parsed: Result<f64, ParseFloatError> = text.parse();
    let float = match parsed {
        Ok(v) => v,
        Err(_) => 0.0,
    };
    println!("{:x}", float.to_bits());
    let short = "2.5";
    let written: Result<f32, ParseFloatError> = short.parse();
    let narrow = match written {
        Ok(v) => v,
        Err(_) => 0.0,
    };
    println!("{:x}", narrow.to_bits());
    let address: Result<Ipv4Addr, AddrParseError> = "127.0.0.1".parse();
    match address {
        Ok(v) => println!("{}", v),
        Err(_) => println!("refused"),
    }
}
