// kind = "pass"
// stdout = "Some([5, 6])\nSome(\n    [\n        5,\n        6,\n    ],\n)\nNone\n[[1, 2], [3, 4]]\n[\n    [\n        1,\n        2,\n    ],\n    [\n        3,\n        4,\n    ],\n]\n"
// exit = 0
//
// An array as an `Option` payload and as a vector element. Both refused at the
// type ("an `Option` of `[i64; 2]` … is not"), because an element row could not
// carry an array; both now print through the same element list, and the
// alternate form puts the `Some(..)` wrapper on its own lines the way rustc
// does.
// ---
fn main() {
    let some: Option<[i64; 2]> = Some([5, 6]);
    println!("{:?}", some);
    println!("{:#?}", some);
    let none: Option<[i64; 2]> = None;
    println!("{:?}", none);
    let v: Vec<[i64; 2]> = vec![[1, 2], [3, 4]];
    println!("{:?}", v);
    println!("{:#?}", v);
}
