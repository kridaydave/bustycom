//! One error class: a name that does not resolve.
#![allow(dead_code, unused_variables)]

pub fn missing() {
    let _ = crate::nowhere::at_all(); //~ ERROR E0433
}
