// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// A crate-level lint attribute decides no more than a lint level, so it is
// accepted and said out loud rather than refused: `#![no_std]` asks for the build
// this compiler already is. The header attributes that do decide what the file
// means — `#![cfg(…)]`, `#![cfg_attr(…)]`, `#![no_main]` — are still refused by
// name, one attribute at a time.
// ---
#![allow(dead_code)]
fn main() { println!("x"); }
