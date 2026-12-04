//! One error class: a struct literal that leaves a field out.
#![allow(dead_code, unused_variables)]

pub struct Pair {
    pub left: u8,
    pub right: u8,
}

pub fn build() -> Pair {
    Pair { left: 1 } //~ ERROR E0063
}
