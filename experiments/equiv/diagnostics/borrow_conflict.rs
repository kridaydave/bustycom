//! One error class: a mutable and a shared borrow at the same time.
#![allow(dead_code, unused_variables)]

pub fn conflict(values: &mut Vec<u32>) {
    let shared = &values[0];
    values.push(1); //~ ERROR E0502
    let _ = shared;
}
