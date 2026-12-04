//! One error class: a value used after it was moved.
#![allow(dead_code, unused_variables)]

pub fn moved() {
    let owned = String::from("text");
    let taken = owned;
    let again = owned; //~ ERROR E0382
}
