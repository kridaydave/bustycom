//! One error class: a borrow that outlives its owner.
#![allow(dead_code, unused_variables)]

pub fn outliving<'a>() -> &'a String {
    let local = String::from("temporary");
    &local //~ ERROR E0515
}
