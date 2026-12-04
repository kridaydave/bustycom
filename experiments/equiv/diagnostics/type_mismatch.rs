//! One error class: a value of the wrong type.
#![allow(dead_code, unused_variables)]

pub fn wrong() {
    let n: u32 = "not a number"; //~ ERROR E0308
}

pub fn also_wrong(x: u8) -> i64 {
    x //~ ERROR E0308
}
