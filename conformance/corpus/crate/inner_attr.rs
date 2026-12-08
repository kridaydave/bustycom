// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// A crate-level lint attribute decides no more than a lint level, so it is
// accepted and said out loud rather than refused, and `#![no_std]` is reported the
// same way: this build's prelude is present in every crate, so there is no `std`
// for it to remove. The header attributes that do decide what the file means —
// `#![cfg(…)]`, `#![cfg_attr(…)]`, `#![no_main]`, and any path this build has not
// classified — are refused by name, one attribute at a time.
// ---
#![allow(dead_code)]
fn main() { println!("x"); }
