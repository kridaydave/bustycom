//! One error class: a type that does not meet a bound.
#![allow(dead_code, unused_variables)]

pub struct Plain;

fn needs_default<T: Default>(value: T) -> T {
    value
}

pub fn call() {
    needs_default(Plain); //~ ERROR E0277
}
