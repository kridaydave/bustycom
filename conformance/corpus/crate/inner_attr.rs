// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// A crate-level attribute changes what the file means (`#![no_std]` above all), so
// it is refused rather than ignored.
// ---
#![allow(dead_code)]
fn main() { println!("x"); }
